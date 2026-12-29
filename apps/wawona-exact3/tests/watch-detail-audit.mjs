#!/usr/bin/env bun
// Watch detail/form/Settings route audit using real CDP pointer and wheel events.
// Diagnostic mask only (not a hardware claim). Zero programmatic .click() or scrollTop=.
// Usage: bun apps/wawona-exact3/tests/watch-detail-audit.mjs <pubDir> <shotOutDir> <exactServeMjs> <chromeBin>
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';

const [, , pubDir, shotOutDir, serveMjs = process.env.EXACT_SERVE_MJS, chromeBin = process.env.CHROME_BIN] = process.argv;
if (!pubDir || !shotOutDir || !serveMjs || !chromeBin) {
  console.error('usage: bun watch-detail-audit.mjs <pubDir> <shotOutDir> <serveMjs> <chromeBin>');
  process.exit(2);
}
if (shotOutDir) fs.mkdirSync(shotOutDir, { recursive: true });

const servePort = 18820 + Math.floor(Math.random() * 150);
const cdpPort = 19420 + Math.floor(Math.random() * 150);
const server = spawn('bun', [serveMjs, '--publication', pubDir, '--port', String(servePort)], { stdio: 'ignore' });
const chrome = spawn(chromeBin, [`--remote-debugging-port=${cdpPort}`, '--no-first-run', '--disable-gpu', 'about:blank'], { stdio: 'ignore' });

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitUrl(u) {
  for (let i = 0; i < 60; i++) {
    try { const r = await fetch(u); if (r.ok) return r; } catch {}
    await wait(100);
  }
  throw new Error(`timeout ${u}`);
}

try {
  await waitUrl(`http://127.0.0.1:${servePort}/`);
  const targets = await (await waitUrl(`http://127.0.0.1:${cdpPort}/json/list`)).json();
  const ws = new WebSocket((targets.find((t) => t.type === 'page') || targets[0]).webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 0;
  const send = (method, params = {}) => new Promise((res, rej) => {
    const k = ++id;
    const h = (e) => {
      const d = JSON.parse(e.data);
      if (d.id === k) {
        ws.removeEventListener('message', h);
        if (d.error) rej(new Error(JSON.stringify(d.error)));
        else res(d.result);
      }
    };
    ws.addEventListener('message', h);
    ws.send(JSON.stringify({ id: k, method, params }));
  });

  async function tap(selector) {
    const pos = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const el = document.querySelector(${JSON.stringify(selector)});
        if (!el) return null;
        const r = el.getBoundingClientRect();
        if (r.width === 0 || r.height === 0) return null;
        return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) };
      })()`,
    })).result.value;
    assert.ok(pos, `tap target missing or hidden: ${selector}`);
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: pos.x, y: pos.y, button: 'left', clickCount: 1 });
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: pos.x, y: pos.y, button: 'left', clickCount: 1 });
    await wait(260);
  }

  async function wheel(x, y, deltaY, steps = 4) {
    for (let i = 0; i < steps; i++) {
      await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x, y, deltaX: 0, deltaY });
      await wait(90);
    }
    await wait(200);
  }

  async function saveShot(name) {
    if (!shotOutDir) return;
    const { data } = await send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(path.join(shotOutDir, name), Buffer.from(data, 'base64'));
  }


  const profile = JSON.parse(process.env.WATCH_PROFILE || '{"w":192,"h":192,"shape":"round","chin":0}');
  const inspect = async () => (await send('Runtime.evaluate',{returnByValue:true,expression:`(() => {
    const visible = e => {const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&r.bottom>0&&r.top<innerHeight&&getComputedStyle(e).visibility!=='hidden'};
    return {url:location.pathname, viewport:[innerWidth,innerHeight], overflow:document.documentElement.scrollWidth>innerWidth+1, headings:[...document.querySelectorAll('h1,h2,h3,[role=heading]')].filter(visible).map(e=>{const r=document.createRange();r.selectNodeContents(e);const t=r.getBoundingClientRect(),b=e.getBoundingClientRect();return {text:e.textContent.trim(),x:t.left,y:t.top,w:t.width,h:t.height,delta:(t.left+t.right)/2-innerWidth/2,unclipped:t.left>=b.left-0.5&&t.right<=b.right+0.5&&t.top>=b.top-0.5&&t.bottom<=b.bottom+0.5}}), buttons:[...document.querySelectorAll('button,input,select,textarea,[role=button]')].filter(visible).map(e=>({id:e.getAttribute('data-testid'),text:e.getAttribute('aria-label')||e.textContent.trim(),x:Math.round(e.getBoundingClientRect().left),y:Math.round(e.getBoundingClientRect().top),w:Math.round(e.getBoundingClientRect().width),h:Math.round(e.getBoundingClientRect().height)}))};
  })()`})).result.value;
  const captures = {};
  const {w,h,shape,chin}=profile;
  async function capture(name) {
    captures[name]=await inspect();
    await send('Runtime.evaluate',{expression:`(() => {
      document.getElementById('__diag_mask')?.remove();
      const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
      svg.id='__diag_mask';svg.setAttribute('viewBox','0 0 '+${w}+' '+${h});
      Object.assign(svg.style,{position:'fixed',inset:'0',width:'100vw',height:'100vh',zIndex:'2147483647',pointerEvents:'none'});
      const mask=document.createElementNS(svg.namespaceURI,'path');const W=${w},H=${h},S=${JSON.stringify(shape)},c=${chin||0};
      let inner;
      if(S==='rect'){inner='M0 0H'+W+'V'+H+'H0Z';}
      else if(S==='rounded'){const R=24;inner='M'+R+' 0H'+(W-R)+'Q'+W+' 0 '+W+' '+R+'V'+(H-R)+'Q'+W+' '+H+' '+(W-R)+' '+H+'H'+R+'Q0 '+H+' 0 '+(H-R)+'V'+R+'Q0 0 '+R+' 0Z';}
      else {const cx=W/2,cy=H/2,r=W/2;inner='M'+cx+' 0A'+r+' '+r+' 0 1 1 '+cx+' '+H+'A'+r+' '+r+' 0 1 1 '+cx+' 0Z';}
      mask.setAttribute('d','M0 0H'+W+'V'+H+'H0Z '+inner);mask.setAttribute('fill','#121212');mask.setAttribute('fill-rule','evenodd');svg.appendChild(mask);if(c>0){const rect=document.createElementNS(svg.namespaceURI,'rect');rect.setAttribute('x','0');rect.setAttribute('y',String(H-c));rect.setAttribute('width',W);rect.setAttribute('height',c);rect.setAttribute('fill','#121212');svg.appendChild(rect);}document.body.appendChild(svg);
    })()`});
    await saveShot(name+'-'+shape+w+'.png');
    await send('Runtime.evaluate',{expression:`document.getElementById('__diag_mask')?.remove()`});
  }
  async function fresh() {
    await send('Page.navigate',{url:'http://127.0.0.1:'+servePort+'/'});
    await wait(500);
  }
  async function action(testid) {
    const selector='[data-testid="'+testid+'"]';
    try {
      for(let i=0;i<8;i++){
        const pos=(await send('Runtime.evaluate',{returnByValue:true,expression:`(() => {const e=document.querySelector(${JSON.stringify(selector)});if(!e)return null;const r=e.getBoundingClientRect(),x=r.left+r.width/2,y=r.top+r.height/2;return {x,y,hit:!!document.elementFromPoint(x,y)&&e.contains(document.elementFromPoint(x,y))}})()`})).result.value;
        if(!pos)throw Error('missing target');
        if(pos.hit&&pos.y>=18&&pos.y<=h-18){await tap(selector);return true;}
        await wheel(w/2,h/2,pos.y>h/2?80:-80,1);
      }
      throw Error('target could not be scrolled into visible hit region');
    }catch(e){console.error(testid,e.message);return false;}
  }
  await send('Emulation.setDeviceMetricsOverride',{width:w,height:h,deviceScaleFactor:2,mobile:true});
  await send('Emulation.setTouchEmulationEnabled',{enabled:true,maxTouchPoints:5});
  const theme=process.env.WATCH_THEME || 'light';
  assert.ok(['light','dark'].includes(theme), 'invalid watch theme');
  await send('Emulation.setEmulatedMedia',{features:[{name:'prefers-color-scheme',value:theme}]});
  await fresh();
  const shapeProbe=(await send('Runtime.evaluate',{returnByValue:true,expression:`({rect:matchMedia('(shape: rect)').matches,round:matchMedia('(shape: round)').matches,shape:matchMedia('(shape)').matches,media:matchMedia('(shape: round)').media,viewTimeline:CSS.supports('animation-timeline','view()'),screen:[screen.width,screen.height],viewport:[innerWidth,innerHeight]})`})).result.value;
  await capture('machines');
  if(await action('wwn.machines.row.apple-container')) {
    await capture('machine-detail');
    const previewSelector='[data-testid="machine-session-thumbnail-empty"]';
    let preview = null;
    for(let i=0;i<7;i++){
      preview=(await send('Runtime.evaluate',{returnByValue:true,expression:`(() => {const e=document.querySelector(${JSON.stringify(previewSelector)});if(!e)return null;const r=e.getBoundingClientRect();return {x:r.left,y:r.top,w:r.width,h:r.height,label:e.getAttribute('aria-label'),text:e.textContent.trim(),externalImages:e.querySelectorAll('img').length};})()`})).result.value;
      if(preview && preview.y>=48 && preview.y+preview.h<=h-12)break;
      await wheel(w/2,h/2,preview&&preview.y<48?-36:36,1);
    }
    assert.ok(preview && preview.y>=48 && preview.y+preview.h<=h-12 && preview.externalImages===0 && preview.text.includes('No preview yet') && preview.label.includes('Apple Container'), `preview state not reachable or misleading: ${JSON.stringify(preview)}`);
    await capture('machine-thumbnail-empty');
    if(await action('inspector-edit')) {
      await capture('edit-machine');
      await wheel(w/2,h*0.7,120,3);
      await capture('edit-machine-scrolled');
    }
  }
  await fresh();
  if(await action('machine-add')) {
    await capture('add-machine');
    await wheel(w/2,h*0.7,110,3);
    await capture('add-machine-scrolled');
  }
  for(const section of ['display','input','graphics','bridge','permissions','dependencies','environment','tags','ssh','about']) {
    await fresh();
    if(!await action('watch-actions-open'))continue;
    if(!await action('watch-settings-open'))continue;

    if(await action('settings-section-'+section)){
      const page=await inspect(); if(page.url!=='/settings/'+section){console.error('wrong route',section,page.url);continue;}
      await capture('settings-'+section);
      if(section==='display'||section==='bridge'){await wheel(w/2,h*0.7,100,3);await capture('settings-'+section+'-scrolled');}
    }
  }
  const expected = {
    'machines': '/', 'machine-detail': '/remote/apple-container', 'machine-thumbnail-empty':'/remote/apple-container',
    'edit-machine': '/m/apple-container', 'edit-machine-scrolled': '/m/apple-container',
    'add-machine': '/add', 'add-machine-scrolled': '/add',
    'settings-display': '/settings/display', 'settings-display-scrolled': '/settings/display',
    'settings-input': '/settings/input', 'settings-graphics': '/settings/graphics',
    'settings-bridge': '/settings/bridge', 'settings-bridge-scrolled': '/settings/bridge',
    'settings-permissions':'/settings/permissions','settings-dependencies':'/settings/dependencies','settings-environment':'/settings/environment','settings-tags':'/settings/tags','settings-ssh':'/settings/ssh','settings-about':'/settings/about',
  };
  for (const [view, route] of Object.entries(expected)) {
    const result = captures[view];
    assert.ok(result, `required capture missing: ${view}`);
    assert.equal(result.url, route, `${view}: incorrect route`);
    assert.deepEqual(result.viewport, [w, h], `${view}: wrong viewport`);
    assert.equal(result.overflow, false, `${view}: horizontal overflow`);
    if(view!=='machines'){
      const title=result.headings[0];
      assert.ok(title && Math.abs(title.delta)<=0.75 && title.unclipped, `${view}: title not centered or clipped ${JSON.stringify(title)}`);
      if(shape==='round' && w===h){
        assert.ok([[title.x,title.y],[title.x+title.w,title.y],[title.x,title.y+title.h],[title.x+title.w,title.y+title.h]].every(([x,y])=>Math.hypot(x-w/2,y-h/2)<=w/2+0.5), `${view}: title crosses circular mask`);
      }
      for(const b of result.buttons.filter(b=>['detail-back','settings-section-back','edit-cancel','add-cancel','add-save','add-save-body'].includes(b.id))){
        assert.ok(title.x>=b.x+b.w-1||title.x+title.w<=b.x+1||title.y>=b.y+b.h-1||title.y+title.h<=b.y+1, `${view}: title overlaps navigation hit target ${b.id}`);
      }
    }
    for (const control of result.buttons) {
      assert.ok(control.x >= -1 && control.x + control.w <= w + 1, `${view}: horizontally clipped control ${control.id}`);
    }
  }
  for (const [view, id] of [['machine-detail','inspector-start'],['add-machine','input-pair-name'],['edit-machine','input-pair-name'],['settings-display','switch-colorOperations'],['settings-input','select-touchInputType'],['settings-graphics','switch-sessionThumbnails'],['settings-bridge','select-guestRuntime']]) {
    assert.ok(captures[view].buttons.some(b=>b.id===id && b.y>=44 && b.y+b.h<=h), `${view}: primary control not in viewport`);
  }
  // The empty state is per-machine, never a seed/mock image, and disappears
  // when the existing Session Thumbnails setting is turned off in real UI.
  await fresh();
  assert.ok(await action('wwn.machines.row.desk'), 'second machine not reachable');
  const previewLabel=await send('Runtime.evaluate',{returnByValue:true,expression:`document.querySelector('[data-testid="machine-session-thumbnail-empty"]')?.getAttribute('aria-label')`});
  assert.equal(previewLabel.result.value,'No session preview for Desktop Linux');
  await fresh();
  assert.ok(await action('watch-actions-open') && await action('watch-settings-open') && await action('settings-section-graphics'), 'graphics settings unreachable');
  assert.ok(await action('switch-sessionThumbnails'), 'thumbnail setting not actionable');
  await fresh();
  assert.ok(await action('wwn.machines.row.apple-container'), 'machine not reachable after preference change');
  const previewOff=await send('Runtime.evaluate',{returnByValue:true,expression:`!document.querySelector('[data-testid="machine-session-thumbnail-empty"]')`});
  assert.equal(previewOff.result.value,true,'preview remains when Session Thumbnails disabled');
  console.log(JSON.stringify({ok:true,profile,theme,shapeProbe,captures,thumbnailChecks:{secondMachine:true,disabledHidden:true}},null,2));
  ws.close()
} finally { try{chrome.kill('SIGTERM')}catch{};try{server.kill('SIGTERM')}catch{} }
