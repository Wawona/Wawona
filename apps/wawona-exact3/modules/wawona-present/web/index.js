// Web canvas + WebSocket bridge viewer for `local/wawona-present` (`wayland-present`).
// Connects to a live `wawona-bridge` WebSocket endpoint to stream real compositor
// frames (image/png, image/jpeg, image/webp blobs) and forward pointer/wheel/key input.
// Renders no fake compositor pixels when disconnected.
export const abi = 1;

export const roster = {
  'wayland-present': {},
  'local-s14-wawona-present-wayland-present': {},
};

function parseProps(propsRaw) {
  try {
    const p = typeof propsRaw === 'string' ? JSON.parse(propsRaw) : (propsRaw || {});
    return {
      machineId: String(p.machineId || p['machine-id'] || ''),
      clientKey: String(p.clientKey || p['client-key'] || 'client'),
      host: String(p.host || ''),
      user: String(p.user || ''),
      port: String(p.port || ''),
      socket: String(p.infoSocket || p['info-socket'] || ''),
      touch: String(p.touch || 'multi-touch'),
      graphics: String(p.graphics || 'inherit'),
    };
  } catch {
    return { machineId: '', clientKey: 'client', host: '', user: '', port: '', socket: '', touch: 'multi-touch', graphics: 'inherit' };
  }
}

function defaultWsUrl(props) {
  if (props.host) {
    const port = props.port || '8090';
    return `ws://${props.host}:${port}/ws/${encodeURIComponent(props.machineId || 'default')}`;
  }
  if (typeof location !== 'undefined' && location.hostname) {
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    return `${proto}//${location.hostname}:8090/ws/${encodeURIComponent(props.machineId || 'default')}`;
  }
  return 'ws://127.0.0.1:8090/ws';
}

function makeEl(tag, styles, text) {
  const node = document.createElement(tag);
  if (styles) Object.assign(node.style, styles);
  if (text !== undefined) node.textContent = text;
  return node;
}

function createSessionViewer(el, propsRaw) {
  el.textContent = '';
  Object.assign(el.style, {
    display: 'flex',
    flexDirection: 'column',
    width: '100%',
    height: '100%',
    minHeight: '360px',
    background: '#0b0d12',
    color: '#e6e9ef',
    borderRadius: '14px',
    overflow: 'hidden',
    position: 'relative',
    fontFamily: 'system-ui, -apple-system, sans-serif',
    boxSizing: 'border-box',
  });

  const bar = makeEl('div', {
    display: 'flex',
    flexWrap: 'wrap',
    alignItems: 'center',
    gap: '8px',
    padding: '10px 14px',
    background: '#141821',
    borderBottom: '1px solid rgba(255,255,255,0.08)',
  });

  const dot = makeEl('span', {
    width: '8px',
    height: '8px',
    borderRadius: '999px',
    background: '#9ca3af',
    flexShrink: '0',
  });

  const titleEl = makeEl('strong', { fontSize: '13px', fontWeight: '600' }, 'Compositor');
  const statusEl = makeEl('span', { fontSize: '12px', color: '#9aa4b2', marginRight: 'auto' }, 'Disconnected');

  const urlInput = makeEl('input', {
    flex: '1 1 200px',
    minWidth: '140px',
    padding: '6px 10px',
    borderRadius: '8px',
    border: '1px solid rgba(255,255,255,0.16)',
    background: '#0b0d12',
    color: '#e6e9ef',
    fontSize: '12px',
  });
  urlInput.type = 'url';
  urlInput.setAttribute('aria-label', 'Wawona bridge WebSocket URL');

  const connectBtn = makeEl('button', {
    padding: '6px 14px',
    borderRadius: '8px',
    border: '0',
    background: '#2563eb',
    color: '#ffffff',
    fontSize: '12px',
    fontWeight: '600',
    cursor: 'pointer',
    minHeight: '32px',
  }, 'Connect');
  connectBtn.type = 'button';

  bar.append(dot, titleEl, statusEl, urlInput, connectBtn);

  const stage = makeEl('div', {
    flex: '1',
    position: 'relative',
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'center',
    minHeight: '300px',
    background: 'radial-gradient(circle at 50% 35%, #161c29 0%, #0b0d12 72%)',
  });

  const canvas = document.createElement('canvas');
  canvas.tabIndex = 0;
  canvas.setAttribute('aria-label', 'Wayland compositor stream canvas');
  Object.assign(canvas.style, {
    width: '100%',
    height: '100%',
    display: 'block',
    outline: 'none',
  });

  const overlay = makeEl('div', {
    position: 'absolute',
    inset: '0',
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'center',
    justifyContent: 'center',
    gap: '8px',
    padding: '24px',
    textAlign: 'center',
    pointerEvents: 'none',
  });

  const overlayTitle = makeEl('div', { fontSize: '15px', fontWeight: '600', color: '#e6e9ef' }, 'Wayland Bridge Viewport Ready');
  const overlayDetail = makeEl('div', { fontSize: '12px', color: '#9aa4b2', maxWidth: '420px', lineHeight: '1.45' }, '');
  const metaEl = makeEl('div', { fontSize: '11px', color: '#7b8798', fontFamily: 'ui-monospace, SFMono-Regular, monospace' }, '');
  overlay.append(overlayTitle, overlayDetail, metaEl);
  stage.append(canvas, overlay);
  el.append(bar, stage);

  const ctx = canvas.getContext('2d');
  let ws = null;
  let hasFrame = false;
  let frameCount = 0;
  let lastResize = '';
  let props = parseProps(propsRaw);
  urlInput.value = defaultWsUrl(props);

  function setStatus(label, color) {
    statusEl.textContent = label;
    dot.style.background = color;
  }

  function applyProps(nextRaw) {
    props = parseProps(nextRaw);
    const id = props.machineId || 'session';
    titleEl.textContent = id;
    if (!ws && !urlInput.dataset.edited) {
      urlInput.value = defaultWsUrl(props);
    }
    const endpoint = props.socket || (props.host ? `${props.host}:${props.port || '22'}` : 'no endpoint set');
    overlayDetail.textContent = `Connect this canvas to a running wawona-bridge WebSocket endpoint to stream live Wayland frames and forward pointer/keyboard input.`;
    metaEl.textContent = `session=${id} · touch=${props.touch} · endpoint=${endpoint}`;
  }

  function resizeCanvas() {
    const rect = stage.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, Math.round(rect.width * dpr));
    const h = Math.max(1, Math.round(rect.height * dpr));
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      const key = `${w}x${h}`;
      if (key !== lastResize) {
        lastResize = key;
        sendInput({ type: 'resize', width: w, height: h });
      }
    }
  }

  function sendInput(payload) {
    if (ws && ws.readyState === WebSocket.OPEN) {
      try {
        ws.send(JSON.stringify(payload));
      } catch {
        // ignore transient send errors while closing
      }
    }
  }

  function disconnect(reason) {
    if (ws) {
      const old = ws;
      ws = null;
      try { old.close(); } catch {}
    }
    connectBtn.textContent = 'Connect';
    connectBtn.style.background = '#2563eb';
    hasFrame = false;
    frameCount = 0;
    overlay.style.display = 'flex';
    if (ctx) ctx.clearRect(0, 0, canvas.width, canvas.height);
    setStatus(reason || 'Disconnected', '#9ca3af');
  }

  function connect() {
    const url = urlInput.value.trim();
    if (!/^wss?:\/\//.test(url)) {
      setStatus('Use ws:// or wss:// URL', '#ef4444');
      return;
    }
    disconnect('Connecting…');
    setStatus('Connecting…', '#f59e0b');
    connectBtn.textContent = 'Disconnect';
    connectBtn.style.background = '#dc2626';
    try {
      const socket = new WebSocket(url);
      socket.binaryType = 'blob';
      ws = socket;
      socket.onopen = () => {
        if (ws !== socket) return;
        setStatus('Connected (awaiting frames)', '#22c55e');
        sendInput({ type: 'hello', machineId: props.machineId, clientKey: props.clientKey, width: canvas.width, height: canvas.height });
      };
      socket.onmessage = async (ev) => {
        if (ws !== socket) return;
        if (ev.data instanceof Blob && ctx) {
          try {
            const bmp = await createImageBitmap(ev.data);
            resizeCanvas();
            ctx.clearRect(0, 0, canvas.width, canvas.height);
            const scale = Math.min(canvas.width / bmp.width, canvas.height / bmp.height);
            const dw = bmp.width * scale;
            const dh = bmp.height * scale;
            ctx.drawImage(bmp, (canvas.width - dw) / 2, (canvas.height - dh) / 2, dw, dh);
            bmp.close();
            frameCount += 1;
            if (!hasFrame) {
              hasFrame = true;
              overlay.style.display = 'none';
            }
            setStatus(`Live · ${frameCount}f`, '#22c55e');
          } catch {
            setStatus('Unsupported frame payload', '#f59e0b');
          }
        }
      };
      socket.onerror = () => {
        if (ws !== socket) return;
        disconnect('No bridge stream at endpoint');
      };
      socket.onclose = () => {
        if (ws !== socket) return;
        disconnect('Stream closed');
      };
    } catch {
      disconnect('WebSocket connection failed');
    }
  }

  urlInput.addEventListener('input', () => { urlInput.dataset.edited = '1'; });
  connectBtn.addEventListener('click', () => { if (ws) disconnect('Disconnected'); else connect(); });

  const onPointer = (type) => (ev) => {
    const r = canvas.getBoundingClientRect();
    sendInput({ type, x: (ev.clientX - r.left) / Math.max(1, r.width), y: (ev.clientY - r.top) / Math.max(1, r.height), button: ev.button });
  };
  canvas.addEventListener('pointerdown', onPointer('pointerdown'));
  canvas.addEventListener('pointermove', onPointer('pointermove'));
  canvas.addEventListener('pointerup', onPointer('pointerup'));
  canvas.addEventListener('wheel', (ev) => sendInput({ type: 'wheel', dx: ev.deltaX, dy: ev.deltaY }), { passive: true });
  canvas.addEventListener('keydown', (ev) => sendInput({ type: 'keydown', key: ev.key, code: ev.code }));
  canvas.addEventListener('keyup', (ev) => sendInput({ type: 'keyup', key: ev.key, code: ev.code }));

  const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(() => resizeCanvas()) : null;
  if (ro) ro.observe(stage);
  resizeCanvas();
  applyProps(propsRaw);

  return {
    el,
    applyProps,
    destroy() {
      if (ro) ro.disconnect();
      disconnect();
      el.textContent = '';
    },
  };
}

function renderNonPresentNotice(el, machineId) {
  el.textContent = machineId.startsWith('settings-')
    ? 'Host settings are configured in this app.'
    : machineId === 'organization'
      ? 'Machine organization list.'
      : 'Profile controls.';
  el.setAttribute('role', 'status');
}

export function create(_tag, el, props, _emit) {
  const parsed = parseProps(props);
  if (parsed.machineId.startsWith('settings-') || parsed.machineId === 'organization' || parsed.machineId === 'inspector' || parsed.machineId === 'draft-tags') {
    renderNonPresentNotice(el, parsed.machineId);
    return { el, nonPresent: true };
  }
  return createSessionViewer(el, props);
}

export function setProps(handle, props) {
  if (handle.nonPresent) {
    renderNonPresentNotice(handle.el, parseProps(props).machineId);
  } else {
    handle.applyProps(props);
  }
}

export function destroy(handle) {
  if (handle.destroy) {
    handle.destroy();
  } else {
    handle.el.textContent = '';
  }
}
