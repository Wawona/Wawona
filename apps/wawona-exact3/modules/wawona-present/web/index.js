// Browser presentation surface for the Exact local/wawona-present module.
// Read-only by default. A separately authenticated pointer lease gates the
// actual image. Keyboard requires another explicit grant and canvas focus.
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

// Physical DOM codes map to Linux evdev, not localized text or browser keyCode.
// Ctrl/Alt/Meta, Tab, Escape, function, lock, media and OS keys are deliberately
// absent so browser navigation and shortcuts continue to work.
const KEY_CODES=Object.freeze({
  Digit1:2,Digit2:3,Digit3:4,Digit4:5,Digit5:6,Digit6:7,Digit7:8,Digit8:9,Digit9:10,Digit0:11,Minus:12,Equal:13,
  Backspace:14,KeyQ:16,KeyW:17,KeyE:18,KeyR:19,KeyT:20,KeyY:21,KeyU:22,KeyI:23,KeyO:24,KeyP:25,BracketLeft:26,BracketRight:27,Enter:28,
  KeyA:30,KeyS:31,KeyD:32,KeyF:33,KeyG:34,KeyH:35,KeyJ:36,KeyK:37,KeyL:38,Semicolon:39,Quote:40,Backquote:41,ShiftLeft:42,Backslash:43,
  KeyZ:44,KeyX:45,KeyC:46,KeyV:47,KeyB:48,KeyN:49,KeyM:50,Comma:51,Period:52,Slash:53,ShiftRight:54,Space:57,
  Home:102,ArrowUp:103,PageUp:104,ArrowLeft:105,ArrowRight:106,End:107,ArrowDown:108,PageDown:109,Delete:111,
});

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
    background: 'Canvas', color: 'CanvasText', overflowX: 'hidden', overflowY: 'auto', maxWidth: '100%',
    containerType: 'inline-size',
  });

  const bar = node('form', {
    display: 'flex', alignItems: 'center', flexWrap: 'wrap', gap: '6px 8px',
    flex: '0 0 auto', width: '100%', maxWidth: '100%', minWidth: '0', boxSizing: 'border-box',
    fontSize: '0.875rem', padding: '4px 12px', borderBottom: '1px solid color-mix(in srgb, CanvasText 18%, Canvas)',
  });
  bar.setAttribute('aria-label', 'Connect to Wayland bridge');
  bar.dataset.wawonaViewerToolbar='';
  // The native details element and container layout respond to available
  // width without JavaScript resize listeners or focus-changing reparenting.
  const densityStyle=node('style',null,`
    [data-wawona-viewer-toolbar]>[data-wawona-viewer-status]{flex:1 1 100%}
    [data-wawona-viewer-toolbar]>details{flex:1 1 100%}
    [data-wawona-viewer-toolbar][data-live]>[data-wawona-viewer-status]{flex-basis:9rem}
    [data-wawona-viewer-toolbar][data-live]>details:not([open]){flex:0 0 auto}
    @container (max-width:35rem){
      [data-wawona-viewer-toolbar][data-live]>[data-wawona-viewer-status]{flex-basis:100%}
    }`);
  const status = node('div', {minWidth:'0',fontWeight:'600',alignSelf:'center'}, 'Disconnected');
  status.dataset.wawonaViewerStatus='';
  status.setAttribute('role', 'status');
  status.setAttribute('aria-live', 'polite');
  const bridge = field('Bridge WebSocket URL', 'url');
  const token = field('Session token', 'password');
  const button = node('button', {
    font: 'inherit', minHeight: '44px', minWidth: '44px', padding: '7px 12px',
  }, 'Connect');
  button.type = 'submit';
  const actions = node('div', {display:'flex', flexWrap:'wrap', alignItems:'center', gap:'6px', minWidth:'0'});
  const releaseButton = node('button', {font:'inherit', minHeight:'44px', minWidth:'44px', padding:'7px 12px', display:'none'}, 'Release control');
  releaseButton.type='button';
  releaseButton.setAttribute('aria-label','Release pointer control');
  actions.append(releaseButton,button);
  const details = node('details', {minWidth:'0',maxWidth:'100%'});
  details.open = true;
  const summary = node('summary', {font:'inherit', cursor:'pointer', minWidth:'44px', minHeight:'44px', lineHeight:'44px'}, 'Bridge connection');
  summary.setAttribute('aria-label','Bridge connection & controls');
  const connectionFields = node('div', {display: 'flex', flexWrap: 'wrap', gap: '8px', paddingTop: '4px'});
  connectionFields.append(bridge.label,token.label);
  details.append(summary,connectionFields);
  const pointerGroup = node('div', {display: 'none', flexWrap: 'wrap', gap: '6px 8px', alignItems: 'center', width: '100%'});
  const pointerToken = field('Pointer control token', 'password');
  const pointerButton = node('button', {font: 'inherit', minHeight: '44px', padding: '8px 14px'}, 'Enable pointer control');
  pointerButton.type = 'button';
  const pointerFeedback=node('span',{fontSize:'0.875rem',flexBasis:'100%'});
  pointerFeedback.setAttribute('aria-live','polite');
  pointerGroup.append(pointerToken.label, pointerButton,pointerFeedback);
  const keyboardDetails=node('details',{display:'none',flexBasis:'100%',minWidth:'0'});
  const keyboardSummary=node('summary',{fontSize:'0.875rem',cursor:'pointer',minHeight:'44px',lineHeight:'44px'},'Keyboard control (optional)');
  const keyboardFields=node('div',{display:'flex',flexWrap:'wrap',gap:'6px 8px',alignItems:'center'});
  const keyboardToken=field('Keyboard control token','password');
  const keyboardButton=node('button',{font:'inherit',minHeight:'44px',padding:'8px 14px'},'Enable keyboard control');
  keyboardButton.type='button';
  const keyboardFeedback=node('span',{fontSize:'0.875rem',flexBasis:'100%'});
  keyboardFeedback.setAttribute('aria-live','polite');
  keyboardFields.append(keyboardToken.label,keyboardButton,keyboardFeedback);
  keyboardDetails.append(keyboardSummary,keyboardFields);
  const touchDetails=node('details',{display:'none',minWidth:'0'});
  const touchSummary=node('summary',{font:'inherit',cursor:'pointer',minHeight:'44px',lineHeight:'44px'},'Native touch (optional)');
  const touchFields=node('div',{display:'flex',flexWrap:'wrap',gap:'6px 8px',alignItems:'center'});
  const touchToken=field('Native touch control token','password');
  const touchButton=node('button',{font:'inherit',minHeight:'44px',padding:'7px 12px'},'Enable native touch control');
  touchButton.type='button';
  const touchFeedback=node('span',{fontSize:'0.875rem',flexBasis:'100%'});
  touchFeedback.setAttribute('aria-live','polite');
  touchFields.append(touchToken.label,touchButton,touchFeedback);
  touchDetails.append(touchSummary,touchFields);
  const capabilityNote=node('p',{fontSize:'0.875rem',margin:'4px 0',display:'none'});
  const controlFields=node('div',{display:'flex',flexDirection:'column',gap:'8px',padding:'4px 0'});
  controlFields.append(pointerGroup,capabilityNote,keyboardDetails,touchDetails);
  details.append(controlFields);
  bar.append(status,details,actions);

  const stage = node('div', {
    flex: '1 1 auto', position: 'relative', minWidth: '0', minHeight: '200px',
    background: 'color-mix(in srgb, Canvas 94%, CanvasText)', overflow: 'hidden',
  });
  const canvas = node('canvas', {
    position: 'absolute', inset: '0', width: '100%', height: '100%', display: 'block',
    pointerEvents: 'none',
  });
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', 'Read-only Wayland frame stream');
  const empty = node('div', {
    position: 'absolute', inset: '0', display: 'grid', placeContent: 'center',
    padding: '24px', textAlign: 'center', pointerEvents: 'none',
  }, 'Connect to an authenticated Wawona bridge. Pointer control requires a separate grant.');
  stage.append(canvas, empty);
  el.append(densityStyle,bar,stage);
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
  let pointerLease = null;
  let pointerHeld = false;
  let pointerAvailable = false;
  let scrollAvailable = false;
  let touchAvailable=false;
  let touchActive=false;
  let touchPending=false;
  let touchId=null;
  let keyboardAvailable=false;
  let keyboardActive=false;
  let keyboardPending=false;
  const heldKeys=new Set();
  let pointerPending = false;
  let pointerId = null;

  bridge.input.value = suggestedUrl(id);

  function setStatus(message) {
    // A stable live region must not announce a counter for every video frame.
    if(status.getAttribute('aria-label')===message)return;
    status.setAttribute('aria-label',message);
    const concise=message.startsWith('Live (pointer and scroll control;')?'Live · Pointer + scroll':
      message.startsWith('Live (pointer control;')?'Live · Pointer':
      message==='Live (pointer, scroll and keyboard control)'?'Live · Pointer + scroll + keyboard':
      message==='Live (pointer and keyboard control)'?'Live · Pointer + keyboard':
      message==='Live (pointer and native single-touch control)'?'Live · Pointer + native touch':message;
    status.textContent=concise;
  }

  function liveStatus() {
    return pointerLease===null?'Live (read-only)':touchActive?'Live (pointer and native single-touch control)':keyboardActive?(scrollAvailable?'Live (pointer, scroll and keyboard control)':'Live (pointer and keyboard control)'):`Live (${scrollAvailable?'pointer and scroll control':'pointer control'}; keyboard ${keyboardAvailable?'not granted':'unavailable'})`;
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

  function sendPointer(message) {
    if (!connection || connection.readyState !== WebSocket.OPEN || !welcomed) return false;
    if (connection.bufferedAmount > 8192) { disconnect('Pointer control transport overloaded.'); return false; }
    try { connection.send(JSON.stringify(message)); return true; } catch { return false; }
  }

  function releaseKeyboard(notify=true) {
    const lease=pointerLease;
    const shouldNotify=keyboardActive||keyboardPending;
    keyboardActive=false;
    keyboardPending=false;
    heldKeys.clear();
    canvas.removeAttribute('tabindex');
    keyboardToken.input.disabled=false;
    keyboardToken.input.value='';
    keyboardToken.label.style.display='flex';
    keyboardButton.disabled=false;
    keyboardButton.textContent='Enable keyboard control';
    keyboardSummary.textContent='Keyboard control (optional)';
    keyboardFeedback.textContent='';
    keyboardDetails.open=false;
    keyboardDetails.style.display=keyboardAvailable&&pointerLease!==null?'block':'none';
    if (pointerLease!==null&&keyboardAvailable) capabilityNote.textContent='Keyboard needs a separate grant.';
    if (pointerLease!==null) canvas.setAttribute('aria-label',touchActive?'Wayland frame stream with pointer and native touch control':'Wayland frame stream with pointer control');
    if (notify&&shouldNotify&&lease!==null) sendPointer({type:'release_keyboard',lease});
    if(bitmap&&welcomed)setStatus(liveStatus());
  }

  function cancelTouchContact(notify=true) {
    const old=touchId;
    touchId=null;
    if(old===null)return;
    if(notify&&touchActive&&pointerLease!==null)sendPointer({type:'touch_cancel',lease:pointerLease});
    if(canvas.hasPointerCapture(old))canvas.releasePointerCapture(old);
  }
  function releaseTouch(notify=true) {
    const active=touchActive||touchPending;
    cancelTouchContact(false);
    touchActive=false;touchPending=false;
    touchToken.input.disabled=false;
    touchToken.input.value='';
    touchToken.label.style.display='flex';
    touchButton.disabled=false;
    touchButton.textContent='Enable native touch control';
    touchSummary.textContent='Native touch (optional)';
    touchFeedback.textContent='';
    touchDetails.open=false;
    touchDetails.style.display=touchAvailable&&pointerLease!==null?'block':'none';
    if(pointerLease!==null&&touchAvailable)capabilityNote.textContent='Native single-touch control requires a separate grant; pointer emulation remains distinct.';
    if(pointerLease!==null)canvas.setAttribute('aria-label','Wayland frame stream with pointer control');
    if(notify&&active&&pointerLease!==null)sendPointer({type:'release_touch',lease:pointerLease});
    if(bitmap&&welcomed)setStatus(liveStatus());
  }

  function releasePointer(notify = true) {
    const socket = connection;
    const shouldNotify = pointerLease !== null || pointerPending;
    releaseKeyboard(false);
    releaseTouch(false);
    pointerLease = null;
    keyboardDetails.style.display='none';
    touchDetails.style.display='none';
    pointerPending = false;
    pointerHeld = false;
    if (pointerId !== null && canvas.hasPointerCapture(pointerId)) canvas.releasePointerCapture(pointerId);
    pointerId = null;
    canvas.style.pointerEvents = 'none';
    canvas.style.touchAction = '';
    canvas.setAttribute('aria-label', 'Read-only Wayland frame stream');
    pointerToken.input.disabled = false;
    pointerToken.label.style.display = 'flex';
    pointerToken.input.value = '';
    pointerButton.disabled = false;
    pointerButton.textContent = 'Enable pointer control';
    if(document.activeElement===releaseButton)summary.focus({preventScroll:true});
    releaseButton.style.display='none';
    pointerGroup.style.display=pointerAvailable?'flex':'none';
    capabilityNote.style.display='none';
    capabilityNote.textContent='';
    pointerFeedback.textContent = '';
    if (notify && shouldNotify && socket?.readyState === WebSocket.OPEN) {
      // No recursive overload path: a congested control connection is closed.
      if (socket.bufferedAmount <= 8192) {
        try { socket.send(JSON.stringify({type: 'release_pointer'})); } catch { socket.close(); }
      } else socket.close();
    }
    if (bitmap && welcomed) setStatus('Live (read-only)');
  }

  function disconnect(message = 'Disconnected') {
    releasePointer();
    pointerAvailable = false;
    scrollAvailable = false;
    keyboardAvailable=false;
    touchAvailable=false;
    touchDetails.style.display='none';
    keyboardDetails.style.display='none';
    pointerGroup.style.display = 'none';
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
    delete bar.dataset.live;
    bar.insertBefore(details,actions);
    summary.textContent='Bridge connection';
    details.open = true;
    token.label.style.display = 'flex';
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
        if (pointerLease && bitmap && (bitmap.width !== decoded.width || bitmap.height !== decoded.height)) releasePointer();
        if (bitmap) bitmap.close();
        bitmap = decoded;
        frameCount += 1;
        canvas.dataset.frameCount = String(frameCount);
        empty.style.display = 'none';
        setStatus(liveStatus());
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
          // Once live, give the actual client the space. Use the browser's
          // native disclosure rather than a simulated popup or hidden modal.
          const focusedConnectionField = details.contains(document.activeElement);
          details.open = false;
          bar.append(details);
          summary.textContent='Controls';
          bar.dataset.live='';
          token.label.style.display = 'none';
          if (focusedConnectionField) button.focus({preventScroll:true});
          pointerAvailable = msg.pointer_available === true;
          scrollAvailable = pointerAvailable && msg.scroll_available === true;
          keyboardAvailable=pointerAvailable&&msg.keyboard_available===true;
          touchAvailable=pointerAvailable&&msg.touch_available===true;
          pointerGroup.style.display = pointerAvailable ? 'flex' : 'none';
          clearTimeout(welcomeTimer);
          setStatus('Authenticated (awaiting frames, read-only)');
        } else if (msg.type === 'pointer_granted' && pointerPending) {
          if (!Number.isSafeInteger(msg.lease) || msg.lease < 1 || !bitmap ||
              msg.width !== bitmap.width || msg.height !== bitmap.height || (msg.scroll_available === true) !== scrollAvailable) {
            releasePointer(); return;
          }
          pointerLease = msg.lease;
          pointerPending = false;
          keyboardAvailable=keyboardAvailable&&msg.keyboard_available===true;
          touchAvailable=touchAvailable&&msg.touch_available===true;
          touchDetails.style.display=touchAvailable?'block':'none';
          keyboardDetails.style.display=keyboardAvailable?'block':'none';
          pointerButton.disabled = false;
          const focusedControl=pointerGroup.contains(document.activeElement);
          pointerToken.label.style.display = 'none';
          pointerGroup.style.display='none';
          pointerFeedback.textContent='';
          releaseButton.style.display='inline-block';
          capabilityNote.style.display='block';
          capabilityNote.textContent=touchAvailable?'Native single-touch control requires a separate grant; pointer emulation remains distinct.':keyboardAvailable?'Keyboard needs a separate grant.':scrollAvailable?'Keyboard unavailable.':'Keyboard and scrolling unavailable.';
          details.open=false;
          if(focusedControl)releaseButton.focus({preventScroll:true});
          canvas.style.pointerEvents = 'auto';
          // Keep browser pan and pinch zoom. Pointer cancellation releases the lease.
          canvas.style.touchAction = 'manipulation';
          canvas.setAttribute('aria-label','Wayland frame stream with pointer control');
          setStatus(liveStatus());
        } else if (msg.type==='keyboard_granted'&&keyboardPending&&pointerLease!==null&&msg.lease===pointerLease) {
          keyboardPending=false;
          keyboardActive=true;
          capabilityNote.textContent='Keyboard active. Press Escape to release keyboard control.';
          keyboardButton.disabled=false;
          keyboardButton.textContent='Release keyboard control';
          keyboardToken.label.style.display='none';
          keyboardSummary.textContent='Keyboard active (Escape to release)';
          keyboardFeedback.textContent='Only supported physical keys while the frame has focus.';
          keyboardDetails.open=false;
          details.open=false;
          canvas.tabIndex=0;
          canvas.setAttribute('aria-label','Wayland frame stream with pointer and keyboard control');
          canvas.focus({preventScroll:true});
          if(document.activeElement!==canvas) releaseKeyboard();
          else setStatus(liveStatus());
        } else if(msg.type==='touch_granted'&&touchPending&&pointerLease!==null&&msg.lease===pointerLease) {
          touchPending=false;touchActive=true;
          const focusedTouch=touchDetails.contains(document.activeElement);
          touchToken.label.style.display='none';touchButton.disabled=false;
          touchButton.textContent='Release native touch control';
          touchSummary.textContent='Native touch active';
          touchFeedback.textContent='One native touch contact. Browser pan, pinch and system gestures stay local.';
          capabilityNote.textContent='Native touch active; mouse pointer remains separately scoped.';
          touchDetails.open=false;details.open=false;
          if(focusedTouch)releaseButton.focus({preventScroll:true});
          canvas.setAttribute('aria-label','Wayland frame stream with pointer and native touch control');
          setStatus(liveStatus());
        } else if(msg.type==='touch_denied') {
          releaseTouch(touchActive);
          if(touchAvailable&&pointerLease!==null){details.open=true;touchDetails.open=true;touchFeedback.textContent='Native touch denied or expired. Check its separate token.';}
        } else if(msg.type==='touch_released') {
          releaseTouch(false);
        } else if (msg.type==='keyboard_denied') {
          releaseKeyboard(keyboardActive);
          if(keyboardAvailable&&pointerLease!==null){details.open=true;keyboardDetails.open=true;keyboardFeedback.textContent='Keyboard control denied or expired. Check its separate token.';}
        } else if(msg.type==='keyboard_released') {
          releaseKeyboard(false);
        } else if (msg.type === 'pointer_denied') {
          releasePointer(pointerLease !== null);
          details.open=true;
          pointerFeedback.textContent='Pointer control denied or expired. Check the separate control token.';
        } else if (msg.type === 'pointer_released') {
          releasePointer(false);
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

  releaseButton.addEventListener('click',()=>releasePointer());
  pointerButton.addEventListener('click', () => {
    if (pointerLease !== null || pointerPending) { releasePointer(); return; }
    if (!pointerAvailable || !bitmap || !TOKEN.test(pointerToken.input.value)) {
      pointerFeedback.textContent='Wait for a frame and enter a valid separate control token.'; return;
    }
    pointerFeedback.textContent='Requesting pointer control…';
    const token = pointerToken.input.value;
    pointerToken.input.value = '';
    pointerToken.input.disabled = true;
    pointerPending = true;
    pointerButton.disabled = true;
    if (!sendPointer({type:'claim_pointer',token,width:bitmap.width,height:bitmap.height})) releasePointer(false);
  });

  touchButton.addEventListener('click',()=>{
    if(touchActive||touchPending){releaseTouch();return;}
    if(!touchAvailable||pointerLease===null||!TOKEN.test(touchToken.input.value)){
      touchFeedback.textContent='Enter a valid separate native touch token.';return;
    }
    const secret=touchToken.input.value;
    touchToken.input.value='';touchToken.input.disabled=true;touchPending=true;touchButton.disabled=true;
    touchFeedback.textContent='Requesting native touch control…';
    if(!sendPointer({type:'claim_touch',lease:pointerLease,token:secret}))releaseTouch(false);
  });
  keyboardButton.addEventListener('click',()=>{
    if(keyboardActive||keyboardPending){releaseKeyboard();return;}
    if(!keyboardAvailable||pointerLease===null||!TOKEN.test(keyboardToken.input.value)){
      keyboardFeedback.textContent='Enter a valid separate keyboard token.';return;
    }
    const token=keyboardToken.input.value;
    keyboardToken.input.value='';
    keyboardToken.input.disabled=true;
    keyboardPending=true;
    keyboardButton.disabled=true;
    keyboardFeedback.textContent='Requesting keyboard control…';
    if(!sendPointer({type:'claim_keyboard',lease:pointerLease,token}))releaseKeyboard(false);
  });
  canvas.addEventListener('keydown',event=>{
    if(!keyboardActive||pointerLease===null||document.activeElement!==canvas)return;
    if(event.code==='Escape'){releaseKeyboard();return;}
    // Browser/OS shortcuts, composition and Tab navigation stay local.
    if(event.ctrlKey||event.metaKey||event.altKey||event.isComposing)return;
    const code=KEY_CODES[event.code];
    if(!Number.isInteger(code))return;
    if(heldKeys.has(code)){event.preventDefault();return;}
    if(event.repeat)return;
    if(sendPointer({type:'key',lease:pointerLease,code,pressed:true})){
      heldKeys.add(code);event.preventDefault();
    }
  });
  canvas.addEventListener('keyup',event=>{
    const code=KEY_CODES[event.code];
    if(!keyboardActive||pointerLease===null||!heldKeys.has(code))return;
    heldKeys.delete(code);
    sendPointer({type:'key',lease:pointerLease,code,pressed:false});
    if(!event.ctrlKey&&!event.metaKey&&!event.altKey)event.preventDefault();
  });
  canvas.addEventListener('blur',()=>releaseKeyboard());

  function pointerCoordinates(event) {
    if (!bitmap || pointerLease === null) return null;
    const rect=canvas.getBoundingClientRect();
    const scale=Math.min(rect.width/bitmap.width,rect.height/bitmap.height);
    if (!scale) return null;
    const x=Math.floor((event.clientX-rect.left-(rect.width-bitmap.width*scale)/2)/scale);
    const y=Math.floor((event.clientY-rect.top-(rect.height-bitmap.height*scale)/2)/scale);
    return x>=0 && y>=0 && x<bitmap.width && y<bitmap.height ? {x,y} : null;
  }
  canvas.addEventListener('pointerdown', event => {
    if(!event.isTrusted)return;
    if(event.pointerType==='touch'&&touchActive){
      if(!event.isPrimary||touchId!==null){cancelTouchContact();return;}
      const at=pointerCoordinates(event);
      if(at&&sendPointer({type:'touch_down',lease:pointerLease,...at})){
        touchId=event.pointerId;
        try{canvas.setPointerCapture(event.pointerId);}catch{cancelTouchContact();}
      }
      return;
    }
    if (!event.isPrimary || event.button!==0 || pointerHeld) return;
    const at=pointerCoordinates(event);
    if (!at) return;
    event.preventDefault();
    if (sendPointer({type:'pointer_button',lease:pointerLease,...at,pressed:true})) {
      pointerHeld=true;pointerId=event.pointerId;
      canvas.setPointerCapture(event.pointerId);
    }
  });
  canvas.addEventListener('pointermove', event => {
    if(!event.isTrusted)return;
    if(event.pointerType==='touch'&&touchActive){
      if(touchId!==event.pointerId)return;
      const at=pointerCoordinates(event);
      if(at)sendPointer({type:'touch_move',lease:pointerLease,...at});else cancelTouchContact();
      return;
    }
    if (!event.isPrimary) return;
    const at=pointerCoordinates(event);
    if (at) sendPointer({type:'move_pointer',lease:pointerLease,...at});
  });
  canvas.addEventListener('pointerup', event => {
    if(!event.isTrusted)return;
    if(event.pointerType==='touch'&&touchActive){
      if(!event.isTrusted||touchId!==event.pointerId)return;
      if(!pointerCoordinates(event)){cancelTouchContact();return;}
      const old=touchId;touchId=null;
      sendPointer({type:'touch_up',lease:pointerLease});
      if(canvas.hasPointerCapture(old))canvas.releasePointerCapture(old);
      return;
    }
    if (!pointerHeld || pointerId!==event.pointerId) return;
    const at=pointerCoordinates(event);
    if (!at) {releasePointer();return;}
    pointerHeld=false;
    sendPointer({type:'pointer_button',lease:pointerLease,...at,pressed:false});
    if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId);
    pointerId=null;
  });
  canvas.addEventListener('wheel', event => {
    // Keep browser/system zoom and shortcut gestures; never capture outside
    // the actual letterboxed image or before explicit pointer opt-in.
    if (!scrollAvailable || pointerLease === null || !event.cancelable ||
        event.ctrlKey || event.metaKey || event.altKey) return;
    const at=pointerCoordinates(event);
    if (!at) return;
    const mode=event.deltaMode;
    const rect=canvas.getBoundingClientRect();
    const delta=(n,page)=>Number.isFinite(n) ? Math.max(-256,Math.min(256,Math.round(n*(mode===1?16:mode===2?page:1)))) : 0;
    const horizontal=delta(event.deltaX,rect.width);
    const vertical=delta(event.deltaY,rect.height);
    if (!horizontal && !vertical) return;
    if (sendPointer({type:'scroll_pointer',lease:pointerLease,...at,horizontal,vertical})) event.preventDefault();
  }, {passive:false});
  canvas.addEventListener('pointercancel', event=>{
    if(!event.isTrusted)return;
    if(event.pointerType==='touch'&&touchActive){if(touchId===event.pointerId)cancelTouchContact();return;}
    releasePointer();
  });
  canvas.addEventListener('lostpointercapture', event=>{
    if(touchActive&&touchId===event.pointerId){cancelTouchContact();return;}
    if(pointerHeld)releasePointer();
  });
  const hide=()=>{if(document.hidden)releasePointer();};
  const blur=()=>releasePointer();
  document.addEventListener('visibilitychange',hide);
  window.addEventListener('blur',blur);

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
        bridge.input.value = suggestedUrl(id);
      }
    },
    destroy() {
      alive = false;
      resize.disconnect();
      document.removeEventListener('visibilitychange',hide);
      window.removeEventListener('blur',blur);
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
