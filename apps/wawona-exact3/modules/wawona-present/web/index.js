// Browser presentation surface for the Exact local/wawona-present module.
// The current bridge carries authenticated PNG frames only; no Wayland seat
// is attached. Do not capture keys, pointer events or gestures until there is
// a separately verified input capability and an explicit control grant.
export const abi = 1;
export const roster = {
  'wayland-present': {},
  'local-s14-wawona-present-wayland-present': {},
};

const MAX_DIMENSION = 4096;
const MAX_PNG_BYTES = 65 * 1024 * 1024;
const SESSION = /^(?!.*\.\.)[A-Za-z0-9._-]{1,64}$/;
const TOKEN = /^[A-Za-z0-9._~-]{16,256}$/;
const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]']);

function machineId(raw) {
  try {
    const p = typeof raw === 'string' ? JSON.parse(raw) : raw;
    return String(p?.machineId || p?.['machine-id'] || '');
  } catch {
    return '';
  }
}

function suggestedUrl(id) {
  if (!SESSION.test(id)) return '';
  if (location.protocol === 'https:') return `wss://${location.host}/ws/${id}`;
  // A machine profile's port is its SSH port, NOT the browser transport port.
  return `ws://127.0.0.1:8090/ws/${id}`;
}

function endpoint(raw, id) {
  if (!SESSION.test(id)) throw new Error('Invalid machine session.');
  const url = new URL(raw);
  if (url.protocol !== 'wss:' && !(url.protocol === 'ws:' && LOOPBACK.has(url.hostname))) {
    throw new Error('Use wss:// for remote endpoints or ws:// on loopback only.');
  }
  if (location.protocol === 'https:' && url.protocol !== 'wss:') {
    throw new Error('An HTTPS app needs a secure wss:// endpoint.');
  }
  if (url.username || url.password || url.search || url.hash) {
    throw new Error('Enter credentials in the token field, never in the URL.');
  }
  if (url.pathname !== `/ws/${id}`) {
    throw new Error('The endpoint must match the selected machine session.');
  }
  return url.href;
}

function node(tag, styles, text) {
  const el = document.createElement(tag);
  if (styles) Object.assign(el.style, styles);
  if (text !== undefined) el.textContent = text;
  return el;
}

function field(labelText, type) {
  const label = node('label', {
    display: 'flex',
    flexDirection: 'column',
    flex: '1 1 12rem',
    gap: '4px',
    minWidth: '0',
    fontSize: '0.875rem',
  }, labelText);
  const input = node('input', {
    font: 'inherit', width: '100%', minHeight: '44px', padding: '8px',
    boxSizing: 'border-box',
  });
  input.type = type;
  input.autocomplete = 'off';
  input.spellcheck = false;
  label.append(input);
  return { label, input };
}

async function decodePng(blob) {
  if (blob.size < 24 || blob.size > MAX_PNG_BYTES) throw new Error('Invalid PNG size');
  const bytes = new Uint8Array(await blob.slice(0, 24).arrayBuffer());
  const signature = [137, 80, 78, 71, 13, 10, 26, 10];
  if (!signature.every((b, i) => bytes[i] === b) ||
      String.fromCharCode(...bytes.slice(12, 16)) !== 'IHDR') {
    throw new Error('Not a PNG frame');
  }
  const view = new DataView(bytes.buffer);
  const width = view.getUint32(16);
  const height = view.getUint32(20);
  if (!width || !height || width > MAX_DIMENSION || height > MAX_DIMENSION) {
    throw new Error('Frame dimensions exceed the bridge budget');
  }
  const bitmap = await createImageBitmap(blob.slice(0, blob.size, 'image/png'));
  if (bitmap.width !== width || bitmap.height !== height) {
    bitmap.close();
    throw new Error('Frame dimensions do not match');
  }
  return bitmap;
}

function createSessionViewer(el, raw) {
  let id = machineId(raw);
  el.textContent = '';
  Object.assign(el.style, {
    display: 'flex', flexDirection: 'column', width: '100%', height: '100%',
    minWidth: '0', minHeight: '0', boxSizing: 'border-box', fontFamily: 'system-ui, sans-serif',
    background: 'Canvas', color: 'CanvasText', overflow: 'hidden',
  });

  const bar = node('form', {
    display: 'flex', alignItems: 'end', flexWrap: 'wrap', gap: '10px',
    padding: '12px', borderBottom: '1px solid GrayText',
  });
  bar.setAttribute('aria-label', 'Connect to Wayland bridge');
  const title = node('strong', { flexBasis: '100%' }, 'Compositor');
  const status = node('div', { flexBasis: '100%', fontSize: '0.875rem' }, 'Disconnected');
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  const bridge = field('Bridge WebSocket URL', 'url');
  const token = field('Session token', 'password');
  const button = node('button', {
    font: 'inherit', minHeight: '44px', padding: '8px 14px',
  }, 'Connect');
  button.type = 'submit';
  bar.append(title, status, bridge.label, token.label, button);

  const stage = node('div', {
    flex: '1 1 auto', position: 'relative', minWidth: '0', minHeight: '200px',
    background: 'Canvas', overflow: 'hidden',
  });
  const canvas = node('canvas', {
    position: 'absolute', inset: '0', width: '100%', height: '100%', display: 'block',
    pointerEvents: 'none',
  });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Read-only Wayland frame stream');
  const empty = node('div', {
    position: 'absolute', inset: '0', display: 'grid', placeContent: 'center',
    padding: '24px', textAlign: 'center',
  }, 'Connect to an authenticated Wawona bridge. Remote input is not supported yet.');
  stage.append(canvas, empty);
  el.append(bar, stage);
  const ctx = canvas.getContext('2d');

  let connection = null;
  let generation = 0;
  let welcomeTimer = null;
  let alive = true;
  let bitmap = null;
  let pending = null;
  let decoding = false;
  let welcomed = false;
  let frameCount = 0;

  title.textContent = id || 'Compositor';
  bridge.input.value = suggestedUrl(id);

  function setStatus(message) {
    // A stable live region must not announce a counter for every video frame.
    if (status.textContent !== message) status.textContent = message;
  }

  function paint() {
    const rect = stage.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const width = Math.min(MAX_DIMENSION, Math.max(1, Math.round(rect.width * dpr)));
    const height = Math.min(MAX_DIMENSION, Math.max(1, Math.round(rect.height * dpr)));
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    if (!bitmap) return;
    const scale = Math.min(width / bitmap.width, height / bitmap.height);
    const dw = bitmap.width * scale;
    const dh = bitmap.height * scale;
    ctx.drawImage(bitmap, (width - dw) / 2, (height - dh) / 2, dw, dh);
  }

  function disconnect(message = 'Disconnected') {
    generation += 1;
    const old = connection;
    connection = null;
    welcomed = false;
    clearTimeout(welcomeTimer);
    pending = null;
    if (old) {
      try { old.close(); } catch {}
    }
    if (bitmap) bitmap.close();
    bitmap = null;
    frameCount = 0;
    canvas.removeAttribute('data-frame-count');
    empty.style.display = 'grid';
    bridge.input.disabled = false;
    token.input.disabled = false;
    token.input.value = '';
    button.textContent = 'Connect';
    paint();
    setStatus(message);
  }

  async function drain() {
    if (decoding) return;
    decoding = true;
    try {
      while (pending && alive) {
        const next = pending;
        pending = null;
        let decoded;
        try {
          decoded = await decodePng(next.blob);
        } catch {
          if (next.generation === generation && connection) {
            disconnect('Bridge sent an invalid or oversized PNG.');
          }
          continue;
        }
        if (next.generation !== generation || !connection || !welcomed || !alive) {
          decoded.close();
          continue;
        }
        // Only one decode is active and only the newest pending frame is kept.
        // Paint in decode order even under sustained input, without starving the display.
        if (bitmap) bitmap.close();
        bitmap = decoded;
        frameCount += 1;
        canvas.dataset.frameCount = String(frameCount);
        empty.style.display = 'none';
        setStatus('Live (read-only)');
        paint();
      }
    } finally {
      decoding = false;
    }
  }

  function connect() {
    let url;
    const secret = token.input.value;
    try {
      url = endpoint(bridge.input.value.trim(), id);
      if (!TOKEN.test(secret)) {
        throw new Error('Enter a 16-256 character URL-safe session token.');
      }
    } catch (error) {
      setStatus(error.message);
      return;
    }
    disconnect('Connecting…');
    if (!ctx || typeof createImageBitmap !== 'function') {
      setStatus('This browser cannot decode the bridge PNG stream.');
      return;
    }
    bridge.input.disabled = true;
    token.input.disabled = true;
    button.textContent = 'Disconnect';
    const attempt = generation;
    const selected = id;
    let socket;
    try {
      // The bridge authenticates the subprotocol. Never put the token in a URL,
      // persistent storage, logs, the app Contract or an HTML attribute.
      socket = new WebSocket(url, `wawona-token.${secret}`);
      socket.binaryType = 'blob';
      connection = socket;
      welcomeTimer = setTimeout(() => {
        if (connection === socket) disconnect('Bridge negotiation timed out.');
      }, 10000);
    } catch {
      disconnect('Could not open the bridge connection.');
      return;
    }
    const current = () => alive && connection === socket && generation === attempt;
    socket.onopen = () => {
      if (!current()) return;
      // Browsers permit a server to omit subprotocol selection. This bridge
      // must explicitly select the requested authenticated subprotocol.
      if (socket.protocol !== `wawona-token.${secret}`) {
        disconnect('Bridge did not negotiate the authenticated protocol.');
      }
      socket.onopen = null;
    };
    socket.onmessage = (event) => {
      if (!current()) return;
      if (typeof event.data === 'string') {
        let msg;
        try { msg = JSON.parse(event.data); } catch {
          disconnect('Invalid bridge message.');
          return;
        }
        if (!welcomed) {
          if (msg.type !== 'welcome' || msg.session !== selected || msg.input !== 'unsupported') {
            disconnect('Bridge session or capability mismatch.');
            return;
          }
          welcomed = true;
          clearTimeout(welcomeTimer);
          setStatus('Authenticated (awaiting frames, read-only)');
        }
        return;
      }
      if (!welcomed || !(event.data instanceof Blob)) {
        disconnect('Bridge sent a frame before authentication.');
        return;
      }
      if (event.data.size < 24 || event.data.size > MAX_PNG_BYTES) {
        disconnect('Bridge sent an invalid or oversized PNG.');
        return;
      }
      pending = { generation: attempt, blob: event.data };
      void drain();
    };
    socket.onerror = () => { if (current()) disconnect('Connection or authentication failed.'); };
    socket.onclose = () => { if (current()) disconnect('Stream closed.'); };
  }

  bar.addEventListener('submit', (event) => {
    event.preventDefault();
    if (connection) disconnect(); else connect();
  });
  const resize = new ResizeObserver(paint);
  resize.observe(stage);
  paint();

  return {
    el,
    applyProps(next) {
      const nextId = machineId(next);
      if (nextId !== id) {
        disconnect('Machine changed. Authenticate the new session.');
        id = nextId;
        title.textContent = id || 'Compositor';
        bridge.input.value = suggestedUrl(id);
      }
    },
    destroy() {
      alive = false;
      resize.disconnect();
      disconnect();
      el.textContent = '';
    },
  };
}

export function create(_tag, el, props, _emit) {
  return createSessionViewer(el, props);
}
export function setProps(handle, props) {
  handle.applyProps(props);
}
export function destroy(handle) {
  handle.destroy();
}
