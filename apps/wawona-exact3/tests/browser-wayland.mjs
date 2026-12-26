// Actual built product, actual WawonaCore guest, actual xdg-shell wl_shm client,
// actual v2 Unix control/pool, and authenticated browser presentation.
// Default read-only verification; optional separately authenticated pointer proof.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { createHash, randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import { mkdir, mkdtemp, rm, writeFile, rename } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
const require = createRequire(import.meta.url);
const playwright = require('playwright');
const playwrightVersion = require('playwright/package.json').version;
const [origin, output, engine, hostPath, guestPath, clientPath] = process.argv.slice(2);
const pointerMode=process.env.WWN_WEB_POINTER_TEST==='1';
const scrollMode=process.env.WWN_WEB_SCROLL_TEST==='1';
const keyboardMode=process.env.WWN_WEB_KEYBOARD_TEST==='1';
const touchMode=process.env.WWN_WEB_TOUCH_TEST==='1';
const touchMotionMode=process.env.WWN_WEB_TOUCH_MOTION_TEST==='1';
assert.ok(!touchMotionMode||touchMode);
assert.ok(!touchMode||(pointerMode&&!scrollMode&&!keyboardMode));
if(touchMode) assert.equal(playwrightVersion,'1.62.0','native test driver relies on exact pinned engine protocols');
assert.ok(!keyboardMode||scrollMode);
assert.ok(!scrollMode || pointerMode);
assert.ok(origin && output && ['chromium','firefox','webkit'].includes(engine)
  && hostPath && guestPath && clientPath);
await mkdir(output, {recursive:true});
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
const receipts = [];
const profiles = [];
const failures = [];
function child(binary, args, env = process.env) {
  const cp = spawn(binary, args, {env, stdio:['ignore','pipe','pipe']});
  const record = {cp, log:'', exit:null, error:null};
  for (const stream of [cp.stdout,cp.stderr]) {
    stream.on('data', data => {record.log = (record.log + data).slice(-256*1024);});
  }
  cp.on('error', e => {record.error = String(e);});
  cp.on('exit', (code, signal) => {record.exit = {code,signal};});
  return record;
}
// Test-only workaround for pinned WPE's native input driver after cancellation:
// genuine mouse/tap down/up is delivered but the native click can be absent.
// A native keyboard activation must demonstrably generate a trusted click.
// Never invoke the product handler directly or dispatch an untrusted event.
async function actualReleaseActivation(button) {
  await button.evaluate(b=>{
    window.wwnReleaseActivation=[];
    for(const type of ['mousedown','mouseup','keydown','click'])b.addEventListener(type,e=>{
      window.wwnReleaseActivation.push({type,trusted:e.isTrusted,targetIsButton:e.target===b,key:e.key??null});
    },{capture:true});
  });
  await button.click();
  await delay(100);
  const mouse=await button.page().evaluate(()=>wwnReleaseActivation.slice());
  assert.ok(mouse.some(e=>e.type==='mousedown'&&e.trusted&&e.targetIsButton)
    &&mouse.some(e=>e.type==='mouseup'&&e.trusted&&e.targetIsButton),'actual native mouse events must hit Release');
  if(mouse.some(e=>e.type==='click')){
    assert.ok(mouse.some(e=>e.type==='click'&&e.trusted&&e.targetIsButton),'native click must hit Release');
    return {mouse,activation:'trusted mouse click',keyboard:null};
  }
  await button.press('Enter');
  const keyboard=(await button.page().evaluate(()=>wwnReleaseActivation.slice())).slice(mouse.length);
  assert.ok(keyboard.some(e=>e.type==='keydown'&&e.trusted&&e.targetIsButton&&e.key==='Enter'));
  assert.ok(keyboard.some(e=>e.type==='click'&&e.trusted&&e.targetIsButton),'native keyboard activation must click actual Release button');
  return {mouse,activation:'trusted keyboard click after WPE mouse click suppression',keyboard};
}
async function eventually(fn, label, processes = [], timeout = 15000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (processes.some(p => p.exit || p.error)) {
      throw new Error(label + ': child exited: ' + JSON.stringify(processes.map(p => [p.exit,p.error])));
    }
    const result = await fn();
    if (result) return result;
    await delay(25);
  }
  throw new Error('Timeout: ' + label);
}
async function terminate(process) {
  if (!process || process.exit || process.error) return;
  process.cp.kill('SIGTERM');
  for (let i=0;i<40 && !process.exit;i++) await delay(25);
  if (!process.exit) process.cp.kill('SIGKILL');
}
async function screenshot(page, name) {
  const file = `${engine}-wayland-${name}.png`;
  const bytes = await page.screenshot({path:join(output,file)});
  receipts.push({file,bytes:bytes.length,sha256:createHash('sha256').update(bytes).digest('hex')});
}
let version;
  for (const mobile of [false,true]) {
    // Browser-level Gecko zoom preferences can outlive a context. Every
    // actual profile uses a fresh browser process, including desktop/phone.
    const browser=await playwright[engine].launch();
    version??=browser.version();
    const name = mobile ? 'phone' : 'desktop';
    const run = await mkdtemp(join(tmpdir(),'wawona-wayland-'));
    const runtime = join(run,'runtime');
    await mkdir(runtime,{mode:0o700});
    const control=join(run,'control.sock'), pool=join(run,'pool');
    const axisExpectedPath=join(run,'axis-expected.txt');
    const touchExpectedPath=join(run,'touch-expected.txt');
    const touchMotionExpectedPath=join(run,'touch-motion-expected.txt');
    const token = randomBytes(24).toString('hex');
    const seatToken = randomBytes(24).toString('hex');
    const keyboardToken=randomBytes(24).toString('hex');
    const touchToken=randomBytes(24).toString('hex');
    const context=await browser.newContext({viewport:mobile?{width:390,height:844}:{width:1100,height:760},hasTouch:mobile||touchMode});
    const page=await context.newPage();
    const errors=[];
    const sockets=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('websocket',ws=>sockets.push(ws.url()));
    await page.addInitScript(()=>{
      const send=WebSocket.prototype.send;
      globalThis.applicationSends=0;
      globalThis.nativeWheels=[];
      globalThis.axisSends=[];
      globalThis.nativeTouchEvents=[];
      globalThis.touchSends=[];
      WebSocket.prototype.send=function(...args){
        globalThis.applicationSends++;
        // Collect only fixture axis fields; never retain credentials or keys.
        try{const m=JSON.parse(args[0]);if(m.type==='scroll_pointer')axisSends.push({horizontal:m.horizontal,vertical:m.vertical});if(['touch_down','touch_move','touch_up','touch_cancel'].includes(m.type))touchSends.push({type:m.type,...(m.x===undefined?{}:{x:m.x,y:m.y})});}catch{}
        return send.apply(this,args);
      };
      for(const type of ['pointerdown','pointermove','pointerup','pointercancel'])window.addEventListener(type,event=>{
        if(event.pointerType!=='touch'||!(event.target instanceof HTMLCanvasElement))return;
        const r=event.target.getBoundingClientRect();
        nativeTouchEvents.push({type,isTrusted:event.isTrusted,primary:event.isPrimary,x:event.clientX,y:event.clientY,rect:{left:r.left,top:r.top,width:r.width,height:r.height}});
      },{capture:true,passive:true});
      window.addEventListener('wheel',event=>{
        if(!(event.target instanceof HTMLCanvasElement))return;
        const mode=event.deltaMode; // Read mode before Gecko deltas, as specified.
        const rect=event.target.getBoundingClientRect();
        const item={mode,dx:event.deltaX,dy:event.deltaY,width:rect.width,height:rect.height,
          ctrl:event.ctrlKey,meta:event.metaKey,alt:event.altKey,cancelable:event.cancelable,isTrusted:event.isTrusted};
        setTimeout(()=>nativeWheels.push({...item,defaultPrevented:event.defaultPrevented}),0);
      },{capture:true,passive:true});
    });
    let host,guest,client;
    try {
      host=child(hostPath,['--control',control,'--pool',pool,'--ws','127.0.0.1:0',
        '--ws-session','apple-container','--ws-token',token,'--ws-allowed-origin',new URL(origin).origin,
        ...(pointerMode?['--ws-seat-grant','apple-container='+seatToken]:[]),...(keyboardMode?['--ws-keyboard-grant','apple-container='+keyboardToken]:[]),...(touchMode?['--ws-touch-grant','apple-container='+touchToken]:[])]);
      const port=await eventually(()=>host.log.match(/ws listening ws:\/\/127\.0\.0\.1:(\d+)\/ws\/<session>/)?.[1],
        'actual host websocket listener',[host]);
      await eventually(()=>host.log.includes('listening control='),'actual Unix control listener',[host]);
      guest=child(guestPath,['--control',control,'--pool',pool,'--runtime-dir',runtime,...(pointerMode?['--pointer-seat']:[]),...(scrollMode?['--scroll-seat']:[]),...(keyboardMode?['--keyboard-seat']:[]),...(touchMode?['--touch-seat']:[])]);
      await eventually(()=>guest.log.includes('scope=one-cpu-surface '+(touchMode?'pointer-touch-opt-in':keyboardMode?'pointer-scroll-keyboard-opt-in':scrollMode?'pointer-scroll-opt-in':pointerMode?'pointer-opt-in':'read-only')),'actual Wawona Wayland socket',[host,guest],30000);
      await page.goto(origin);
      const row=page.getByTestId('wwn.machines.row.apple-container');
      await row.waitFor();
      if(mobile) await row.tap(); else await row.press('Enter');
      const open=page.getByTestId('inspector-start');
      await open.waitFor();
      if(mobile) await open.tap(); else await open.press('Enter');
      const url=page.getByLabel('Bridge WebSocket URL');
      const password=page.getByLabel('Session token');
      const connect=page.getByRole('button',{name:'Connect',exact:true});
      const status=page.getByRole('status');
      const canvas=page.locator('canvas[aria-label*="Wayland frame stream"]');
      await canvas.waitFor();
      await url.fill(`ws://127.0.0.1:${port}/ws/apple-container`);
      await password.fill('incorrect-test-token-not-valid');
      await connect.click();
      await eventually(async()=> (await status.textContent()).includes('authentication failed'),
        'wrong token refused by actual host',[host,guest]);
      assert.equal(await password.inputValue(),'');
      assert.equal(await canvas.evaluate(c=>c.getContext('2d').getImageData(c.width>>1,c.height>>1,1,1).data[3]),0);
      await password.fill(token);
      if(mobile) await connect.tap(); else await password.press('Enter');
      await eventually(async()=> (await status.textContent()).includes('Authenticated (awaiting frames'),
        'authorized actual host awaiting real client',[host,guest]);
      const details=page.locator('details').filter({has:page.locator('summary[aria-label="Bridge connection & controls"]')});
      assert.equal(await details.getAttribute('open'),null,'connection details should collapse on authentication');
      assert.equal(await password.isVisible(),false,'empty session credential should be hidden while live');
      await details.locator(':scope > summary').press('Enter');
      assert.equal(await url.isVisible(),true,'native disclosure should reveal the connection details');
      await details.locator(':scope > summary').press('Enter');
      assert.equal(await url.isVisible(),false);
      const stageRatio=()=>canvas.evaluate(c=>c.getBoundingClientRect().height/innerHeight);
      // The probe is supplied only the dedicated Wayland socket, not a bridge pool path.
      client=child(clientPath,[],{...process.env,XDG_RUNTIME_DIR:runtime,WAYLAND_DISPLAY:'wawona-web-0',WWN_BROWSER_AXIS_EXPECTED:axisExpectedPath,WWN_BROWSER_TOUCH_EXPECTED:touchExpectedPath,WWN_BROWSER_TOUCH_MOTION_EXPECTED:touchMotionExpectedPath,WWN_WEB_TOUCH_MOTION_TEST:touchMotionMode?'1':'0',WWN_WEB_TOUCH_CANCEL_TEST:touchMode?'1':'0'});
      const sample=()=>canvas.evaluate(c=>{
        const w=96,h=64,scale=Math.min(c.width/w,c.height/h);
        const x=(c.width-w*scale)/2,y=(c.height-h*scale)/2;
        const ctx=c.getContext('2d');
        return [[.25,.25],[.75,.25],[.25,.75],[.75,.75]].map(([u,v])=>
          Array.from(ctx.getImageData(Math.floor(x+u*w*scale),Math.floor(y+v*h*scale),1,1).data));
      });
      const yellow=[[255,255,0,255],[255,255,0,255],[255,255,0,255],[255,255,0,255]];
      const quadrants=[[255,0,0,255],[0,255,0,255],[0,0,255,255],[255,255,255,255]];
      await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(yellow),
        'first actual wl_shm client commit pixels',[host,guest,client],30000);
      await screenshot(page,name+'-first');
      await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(quadrants),
        'second actual client commit after wl_buffer.release',[host,guest,client],30000);
      assert.equal(await status.textContent(),'Live (read-only)');
      assert.ok(Number(await canvas.getAttribute('data-frame-count'))>=2);
      const liveStageRatio=await stageRatio();
      assert.ok(liveStageRatio>=0.72,'read-only client stage must retain at least 72% of viewport height after density refinement');
      await screenshot(page,name+'-quadrants');
      await page.setViewportSize(mobile?{width:430,height:780}:{width:940,height:680});
      await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(quadrants),
        'actual displayed frame survives resize',[host,guest,client]);
      assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1),true);
      await canvas.click({force:true});
      await page.keyboard.press('a');
      await page.mouse.wheel(0,80);
      assert.equal(await page.evaluate(()=>applicationSends),0,'read-only path must not send seat input');
      assert.ok(sockets.every(s=>!s.includes(token)&&!s.includes('?')));
      await screenshot(page,name+'-resized');
      let pointerStageRatio=null;
      let touchProof=null;
      let scrollProof=null;
      let themes=[];
      let densityReceipt=null;
      let shortcutReceipt=null;
      const readAxes=()=>[...client.log.matchAll(/actual axis receipt (horizontal|vertical)=(-?\d+(?:\.\d+)?)/g)].map(m=>[m[1],Number(m[2])]);
      if(pointerMode) {
        const enable=page.getByRole('button',{name:'Enable pointer control'});
        const seat=page.getByLabel('Pointer control token');
        assert.equal(await seat.isVisible(),false,'control credentials must be behind the native disclosure');
        await details.locator(':scope > summary').press('Enter');
        assert.equal(await seat.isVisible(),true);
        await seat.fill(token);
        await enable.click();
        await eventually(async()=>await enable.isEnabled(),'viewer token refused as control grant',[host,guest,client]);
        assert.equal(await status.textContent(),'Live (read-only)');
        assert.equal(await seat.inputValue(),'');
        assert.equal(JSON.stringify(await sample()),JSON.stringify(quadrants));
        await seat.fill(seatToken);
        await enable.click();
        await eventually(async()=> (await status.getAttribute('aria-label')).includes(`${scrollMode?'pointer and scroll control':'pointer control'}; keyboard ${keyboardMode?'not granted':'unavailable'}`),
          'authenticated pointer lease acknowledged',[host,guest,client]);
        assert.equal(await seat.isVisible(),false,'control credential field should hide after grant');
        pointerStageRatio=await stageRatio();
        assert.ok(pointerStageRatio>=0.72,'active pointer client stage must retain at least 72% of viewport height after density refinement');
        assert.equal(await details.getAttribute('open'),null,'grant collapses verbose native controls');
        assert.equal(await page.getByRole('button',{name:'Release pointer control'}).isVisible(),true);
        assert.equal(await page.getByRole('button',{name:'Disconnect'}).isVisible(),true);
        const releaseControl=page.getByRole('button',{name:'Release pointer control'});
        await releaseControl.press('Tab');
        const disconnectControl=page.getByRole('button',{name:'Disconnect'});
        assert.ok(await disconnectControl.evaluate(b=>{
          const css=getComputedStyle(b);
          return document.activeElement===b&&b.matches(':focus-visible')&&
            ((css.outlineStyle!=='none'&&parseFloat(css.outlineWidth)>0)||css.boxShadow!=='none');
        }),'native keyboard focus order and painted focus indicator must reach Disconnect');
        const layout=await releaseControl.evaluate(b=>{
          const r=b.getBoundingClientRect();return {height:r.height,width:r.width,visible:r.x>=0&&r.right<=innerWidth+1&&r.y>=0&&r.bottom<=innerHeight+1};
        });
        assert.ok(layout.visible&&layout.height>=44&&layout.width>=44,'release must fit and retain a 44px touch target');
        const compactLayout=await details.locator(':scope > summary').evaluate(summary=>{
          const bar=summary.parentElement.parentElement;
          const title=document.querySelector('[data-testid="wawona-machines-header"] h1');
          const actions=[...bar.querySelectorAll('button')].filter(b=>b.textContent.trim()==='Disconnect'||b.getAttribute('aria-label')==='Release pointer control');
          const rect=e=>{const r=e.getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height,font:parseFloat(getComputedStyle(e).fontSize)};};
          return {summary:rect(summary),actions:actions.map(rect),titleFont:parseFloat(getComputedStyle(title).fontSize),
            viewport:{width:innerWidth,height:innerHeight},bar:rect(bar)};
        });
        const {summary:disclosure,actions:visibleActions,viewport,titleFont}=compactLayout;
        assert.ok(titleFont>=16&&titleFont<=24,'active session title must be a compact readable real heading');
        assert.equal(visibleActions.length,2);
        assert.ok([disclosure,...visibleActions].every(r=>r.h>=44&&r.w>=44&&r.x>=0&&r.x+r.w<=viewport.width+1&&r.y>=0&&r.y+r.h<=viewport.height+1),'native visible actions and disclosure retain 44px targets within viewport');
        assert.ok([disclosure,...visibleActions].every(r=>Math.abs(r.font-disclosure.font)<=0.5),'native toolbar control typography is consistent');
        assert.ok(compactLayout.bar.h<=100,'compact toolbar should not consume more than 100 CSS pixels when closed');
        densityReceipt=compactLayout;
        await screenshot(page,name+'-pointer-enabled');
        if(mobile) await canvas.tap(); else await canvas.click();
        const magenta=Array(4).fill([255,0,255,255]);
        await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(magenta),
          'actual Wayland pointer press and release caused client commit',[host,guest,client],30000);
        assert.ok(client.log.includes('actual wl_pointer press/release triggered magenta commit'));
        await screenshot(page,name+'-pointer-client-commit');
        const themeReceipts=themes;
        const tab=page.getByRole('tab',{selected:true});
        const tabAppearance=()=>tab.evaluate(t=>{
          const text=t.querySelector('span, p, div')||t;
          const fg=getComputedStyle(text).color,bg=getComputedStyle(t).backgroundColor;
          const c=document.createElement('canvas');c.width=c.height=1;const cx=c.getContext('2d');
          const rgb=v=>{cx.clearRect(0,0,1,1);cx.fillStyle=v;cx.fillRect(0,0,1,1);return Array.from(cx.getImageData(0,0,1,1).data);};
          const lum=a=>a.slice(0,3).map(x=>{x/=255;return x<=.04045?x/12.92:((x+.055)/1.055)**2.4;}).reduce((sum,v,i)=>sum+v*[.2126,.7152,.0722][i],0);
          const a=rgb(fg),b=rgb(bg),l1=lum(a),l2=lum(b),cs=getComputedStyle(t);
          return {fg,bg,rgba:[a,b],contrast:(Math.max(l1,l2)+.05)/(Math.min(l1,l2)+.05),overflow:document.documentElement.scrollWidth>innerWidth+1,tabHeight:t.getBoundingClientRect().height,
            nativeContrastFunction:CSS.supports('color','contrast-color(black)'),outline:{style:cs.outlineStyle,width:parseFloat(cs.outlineWidth),color:cs.outlineColor},selected:t.getAttribute('aria-selected')==='true',forcedColorAdjust:cs.forcedColorAdjust};
        });
        const checkTheme=async(theme,mode,pixels)=>{
          await page.emulateMedia({colorScheme:theme});
          await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(pixels),'theme change retains actual Wayland client pixels',[host,guest,client]);
          const proof=await tabAppearance();
          const selectionLength=await page.evaluate(()=>getSelection()?.toString().length||0);
          assert.equal(selectionLength,0,'clean same-state visual capture must precede browser-owned selection');
          themeReceipts.push({theme,mode,selectionLength,...proof});
          assert.ok(!proof.overflow&&proof.rgba.every(c=>c[3]===255)&&proof.contrast>=4.5&&proof.tabHeight>=44&&proof.selected,'selected tab native contrast and target: '+JSON.stringify(proof));
          await screenshot(page,name+'-'+(mode==='keyboard'?'keyboard-':'')+'live-'+theme);
        };
        for(const theme of ['dark','light'])await checkTheme(theme,'pointer',magenta);
        // Exercise the emitted role stylesheet with two local accent scopes
        // and an explicit authored ink override. This is CSS-only capability
        // proof, not a synthetic compositor frame or an old-browser claim.
        const accentScoping=await page.evaluate(()=>{
          const role='var(--exact-accent-text, var(--exact-accent-auto-text, AccentColorText))';
          const scope=document.createElement('div'),probe=document.createElement('span');
          Object.assign(scope.style,{position:'absolute',width:'0',height:'0',overflow:'hidden',visibility:'hidden',pointerEvents:'none'});
          probe.style.color=role;scope.append(probe);document.body.append(scope);
          const cx=document.createElement('canvas').getContext('2d');
          const rgba=v=>{cx.clearRect(0,0,1,1);cx.fillStyle=v;cx.fillRect(0,0,1,1);return Array.from(cx.getImageData(0,0,1,1).data);};
          const ink=()=>rgba(getComputedStyle(probe).color);
          const palette=[['#0075ff',[0,0,0,255]],['#102040',[255,255,255,255]],['#fce044',[0,0,0,255]]];
          const samples=palette.map(([accent,expected])=>{scope.style.setProperty('--exact-accent',accent);return {accent,expected,observed:ink()};});
          scope.style.setProperty('--exact-accent','#102040');
          scope.style.setProperty('--exact-accent-text','#fefefe');
          const override=ink();scope.style.removeProperty('--exact-accent-text');
          // Read the actual relative-color declaration from the emitted CSS,
          // then evaluate that branch directly even on a modern browser.
          const walk=rules=>{for(const r of rules){const v=r.style?.getPropertyValue('--exact-accent-auto-text');if(v?.trim().startsWith('color(from'))return v;if(r.cssRules){const x=walk(r.cssRules);if(x)return x;}}};
          let fallback;
          for(const sheet of document.styleSheets){try{fallback=walk(sheet.cssRules)||fallback;}catch{}}
          const relativeSupported=CSS.supports('color','color(from red xyz-d65 x y z)')&&CSS.supports('opacity','sign(1)');
          const relative=[];
          if(relativeSupported&&fallback){
            probe.style.color=fallback;
            for(const [accent,expected] of palette){scope.style.setProperty('--exact-accent',accent);relative.push({accent,expected,observed:ink()});}
          }
          scope.remove();
          return {samples,override,relativeSupported,relativeDeclarationPresent:!!fallback,relative};
        });
        themeReceipts.push({theme:'accent-scope-lab',mode:'pointer',...accentScoping});
        for(const v of accentScoping.samples)assert.deepEqual(v.observed,v.expected,'nested native accent role must track actual scope');
        assert.deepEqual(accentScoping.override,[254,254,254,255],'explicit authored foreground must remain authoritative');
        assert.ok(accentScoping.relativeDeclarationPresent,'relative contrast fallback must be in emitted stylesheet');
        if(accentScoping.relativeSupported){
          assert.equal(accentScoping.relative.length,3);
          for(const v of accentScoping.relative)assert.deepEqual(v.observed,v.expected,'CSS-only relative contrast branch must produce correct ink');
        }
        const forcedColorsSupported=await page.evaluate(()=>matchMedia('(forced-colors: none)').matches);
        if(forcedColorsSupported){
          await page.emulateMedia({colorScheme:'light',forcedColors:'active'});
          assert.ok(await page.evaluate(()=>matchMedia('(forced-colors: active)').matches),'native forced-colors activated');
          await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(magenta),'forced-colors retains actual Wayland client pixels',[host,guest,client]);
          const proof=await tabAppearance();
          themeReceipts.push({theme:'forced-colors',mode:'pointer',supported:true,...proof});
          assert.ok(proof.selected&&!proof.overflow&&proof.outline.style!=='none'&&proof.outline.width>=2&&proof.forcedColorAdjust!=='none','forced-colors selected native tab retains visible indicator: '+JSON.stringify(proof));
          await screenshot(page,name+'-live-forced-colors');
          await page.emulateMedia({forcedColors:'none'});
        }else themeReceipts.push({theme:'forced-colors',mode:'pointer',supported:false});
        await page.emulateMedia({colorScheme:'light'});
        if(touchMode){
          assert.ok(!client.log.includes('actual wl_touch down'),'pointer emulation before touch grant must not emit wl_touch');
          await details.locator(':scope > summary').press('Enter');
          const touchSummary=page.locator('summary').filter({hasText:'Native touch (optional)'});
          await touchSummary.press('Enter');
          const field=page.getByLabel('Native touch control token');
          const enableTouch=page.getByRole('button',{name:'Enable native touch control'});
          await field.fill(seatToken);await enableTouch.click();
          await eventually(()=>enableTouch.isEnabled(),'pointer token refused for native touch',[host,guest,client]);
          assert.equal(await field.inputValue(),'');
          await field.fill(touchToken);await enableTouch.click();
          await eventually(async()=> (await status.getAttribute('aria-label')).includes('native single-touch control'),'separate native touch grant acknowledged',[host,guest,client]);
          assert.ok(await stageRatio()>=.72);
          assert.equal(await field.isVisible(),false);
          // Synthetic DOM pointer events are not trusted touch input.
          const beforeSynthetic=await page.evaluate(()=>applicationSends);
          await canvas.evaluate(c=>{
            const r=c.getBoundingClientRect();
            for(const type of ['pointerdown','pointerup'])c.dispatchEvent(new PointerEvent(type,{pointerType:'touch',pointerId:999,isPrimary:true,button:0,bubbles:true,clientX:r.x+r.width/2,clientY:r.y+r.height/2}));
          });
          assert.equal(await page.evaluate(()=>applicationSends),beforeSynthetic,'synthetic touch must not enter native seat');
          await page.evaluate(()=>{nativeTouchEvents.length=0;touchSends.length=0;});
          const box=await canvas.boundingBox(),cx=box.x+box.width/2,cy=box.y+box.height/2;
          await page.touchscreen.tap(cx,cy);
          await eventually(async()=>await page.evaluate(()=>nativeTouchEvents.some(e=>e.type==='pointerup')),'trusted native tap observed',[host,guest,client]);
          const native=await page.evaluate(()=>nativeTouchEvents.slice());
          assert.deepEqual(native.map(e=>e.type),['pointerdown','pointerup']);
          assert.ok(native.every(e=>e.isTrusted&&e.primary));
          const down=native[0],r=down.rect,scale=Math.min(r.width/96,r.height/64);
          const expected={x:Math.floor((down.x-r.left-(r.width-96*scale)/2)/scale),y:Math.floor((down.y-r.top-(r.height-64*scale)/2)/scale)};
          assert.ok(expected.x>=0&&expected.x<96&&expected.y>=0&&expected.y<64);
          assert.deepEqual(await page.evaluate(()=>touchSends.slice()),[{type:'touch_down',...expected},{type:'touch_up'}]);
          // Establish fixture-only exact coordinate expectation before observing
          // the actual client result. Only actual wl_touch callbacks fill it.
          await writeFile(touchExpectedPath+'.tmp',expected.x+' '+expected.y+'\n');
          await rename(touchExpectedPath+'.tmp',touchExpectedPath);
          const orange=Array(4).fill([255,128,0,255]);
          await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(orange),'real wl_touch down/frame/up/frame causal client pixels',[host,guest,client],30000);
          assert.ok(client.log.includes('exact actual wl_touch down/frame/up/frame triggered orange commit without mouse emulation'));
          touchProof={trusted_native_events:native,expected_surface_coordinates:expected,actual_client_tap:true,synthetic_refused:true,mouse_emulation_absent:true,stage_height_ratio:await stageRatio(),cancel:null};
          await screenshot(page,name+'-native-touch-client-commit');
          {
            // Test-only browser-native input. Public Playwright touchscreen
            // is tap-only; pinned private engine protocols expose held contacts.
            // Do not dispatch JS events, expose production capability, or relax
            // the actual isTrusted + client callback + causal pixel checks.
            await page.evaluate(()=>{nativeTouchEvents.length=0;touchSends.length=0;});
            let session, protocol, point, cancelPoints;
            if(engine==='chromium'){
              session=await context.newCDPSession(page);
              protocol='Input.dispatchTouchEvent';
              point={x:cx,y:cy,id:1}; cancelPoints=[];
            } else {
              const delegate=page._connection.toImpl(page).delegate;
              const firefox=engine==='firefox';
              session=firefox?delegate._session:delegate._pageProxySession;
              assert.equal(session.constructor.name,firefox?'FFSession':'WKSession');
              protocol=firefox?'Page.dispatchTouchEvent':'Input.dispatchTouchEvent';
              // Gecko and WPE receive the cancelled contact, not an empty
              // array. Reuse the independently observed trusted tap position.
              point={x:native[0].x,y:native[0].y,...(firefox?{}:{id:1})};
              cancelPoints=[point];
            }
            const nativeInput=(type,touchPoints)=>session.send(protocol,{type,touchPoints,modifiers:0});
            const nativeEnd=p=>nativeInput('touchEnd',engine==='chromium'?[]:[p]);
            if(touchMotionMode){
              // Native contact in visible letterbox, outside actual fit, must
              // never produce remote input or pointer emulation.
              const b=await canvas.boundingBox(),fit=Math.min(b.width/96,b.height/64);
              const gapX=(b.width-96*fit)/2,gapY=(b.height-64*fit)/2;
              assert.ok(gapX>5||gapY>5,'native touch proof needs an actual letterbox');
              const outside={...point,x:Math.round(b.x+(gapX>5?gapX/2:b.width/2)),y:Math.round(b.y+(gapY>5?gapY/2:b.height/2))};
              await page.evaluate(()=>{nativeTouchEvents.length=0;touchSends.length=0;});
              const touchCallbacks=()=>[...client.log.matchAll(/actual wl_touch (?:down|up|frame|cancel|motion)/g)].length;
              const pointerCallbacks=()=>[...client.log.matchAll(/actual wl_pointer (?:press|release) count=/g)].length;
              const beforeOutside=[touchCallbacks(),pointerCallbacks()];
              await nativeInput('touchStart',[outside]);await nativeEnd(outside);
              await delay(150);
              const outsideTrace=await page.evaluate(()=>({events:nativeTouchEvents.slice(),sends:touchSends.slice()}));
              await writeFile(join(output,engine+'-wayland-'+name+'-native-touch-outside-trace.json'),JSON.stringify(outsideTrace,null,2)+'\n');
              assert.deepEqual(outsideTrace.events.map(e=>e.type),['pointerdown','pointerup']);
              assert.ok(outsideTrace.events.every(e=>e.isTrusted&&e.primary));
              assert.deepEqual(outsideTrace.sends,[],'outside-fit native contact sent remote touch');
              assert.deepEqual([touchCallbacks(),pointerCallbacks()],beforeOutside,'outside-fit native contact leaked client input');
              await page.evaluate(()=>{nativeTouchEvents.length=0;touchSends.length=0;});
              // Small actual move stays within native browser gesture policy;
              // no CSS gesture override. Independent native DOM readback sets
              // the exact expected remote coordinate, not the wire or client.
              const moved={...point,x:point.x-4,y:point.y-3};
              await nativeInput('touchStart',[point]);
              await eventually(()=>[...client.log.matchAll(/actual wl_touch down id=/g)].length===2,'actual held contact before native motion',[host,guest,client]);
              await nativeInput('touchMove',[moved]);await delay(150);
              await nativeEnd(moved);await delay(150);
              const motionTrace=await page.evaluate(()=>({events:nativeTouchEvents.slice(),sends:touchSends.slice()}));
              await writeFile(join(output,engine+'-wayland-'+name+'-native-motion-trace.json'),JSON.stringify(motionTrace,null,2)+'\n');
              assert.deepEqual(motionTrace.events.map(e=>e.type),['pointerdown','pointermove','pointerup'],'native engine gesture did not deliver a held contact motion; do not override browser gestures');
              assert.ok(motionTrace.events.every(e=>e.isTrusted&&e.primary));
              const map=e=>{
                const r=e.rect,scale=Math.min(r.width/96,r.height/64);
                return {x:Math.floor((e.x-r.left-(r.width-96*scale)/2)/scale),y:Math.floor((e.y-r.top-(r.height-64*scale)/2)/scale)};
              };
              const [start,motion]=motionTrace.events.slice(0,2).map(map);
              assert.notDeepEqual(start,motion,'motion must reach a distinct mapped surface coordinate');
              assert.ok([start,motion].every(p=>p.x>=0&&p.x<96&&p.y>=0&&p.y<64));
              assert.deepEqual(motionTrace.sends,[{type:'touch_down',...start},{type:'touch_move',...motion},{type:'touch_up'}]);
              await writeFile(touchMotionExpectedPath+'.tmp',start.x+' '+start.y+'\n'+motion.x+' '+motion.y+'\n');
              await rename(touchMotionExpectedPath+'.tmp',touchMotionExpectedPath);
              const green=Array(4).fill([0,255,0,255]);
              await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(green),'actual native held motion/frame/up causal client pixels',[host,guest,client],30000);
              assert.ok(client.log.includes('exact actual wl_touch held motion/frame and up triggered green commit'));
              touchProof.motion={protocol,events:motionTrace.events,expected_surface_coordinates:[start,motion],actual_client_motion:true,outside_fit_no_input:true,outside_trusted_events:outsideTrace.events};
              await screenshot(page,name+'-native-touch-motion-commit');
              await page.evaluate(()=>{nativeTouchEvents.length=0;touchSends.length=0;});
            }
            await nativeInput('touchStart',[point]);
            await eventually(()=>[...client.log.matchAll(/actual wl_touch down id=/g)].length===(touchMotionMode?3:2),'actual held native contact reached Wayland client',[host,guest,client]);
            await nativeInput('touchCancel',cancelPoints);
            await eventually(async()=>await page.evaluate(()=>nativeTouchEvents.some(e=>e.type==='pointercancel'&&e.isTrusted)),'actual trusted native pointercancel');
            const cancelTrace=await page.evaluate(()=>({events:nativeTouchEvents.slice(),sends:touchSends.slice()}));
            await writeFile(join(output,engine+'-wayland-'+name+'-native-cancel-trace.json'),JSON.stringify({protocol,playwrightVersion,...cancelTrace},null,2)+'\n');
            assert.deepEqual(cancelTrace.events.map(e=>e.type),['pointerdown','pointercancel']);
            assert.deepEqual(cancelTrace.sends,[{type:'touch_down',...expected},{type:'touch_cancel'}]);
            const blue=Array(4).fill([0,128,255,255]);
            await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(blue),'actual native contact cancel causal client pixels',[host,guest,client],30000);
            const cancelEvents=await page.evaluate(()=>nativeTouchEvents.slice());
            assert.deepEqual(cancelEvents.map(e=>e.type),['pointerdown','pointercancel']);
            assert.ok(cancelEvents.every(e=>e.isTrusted));
            assert.deepEqual(await page.evaluate(()=>touchSends.slice()),[{type:'touch_down',...expected},{type:'touch_cancel'}]);
            assert.ok(client.log.includes('actual held wl_touch cancel triggered blue commit'));
            touchProof.cancel={protocol,playwright_version:playwrightVersion,trusted_native_events:cancelEvents,actual_client_cancel:true};
            await screenshot(page,name+'-native-touch-cancel-commit');
            if(engine==='chromium') await session.detach();
          }
          // Explicit release must stop native touch while the original pointer
          // lease may still emulate a later actual tap as a mouse button.
          await details.locator(':scope > summary').press('Enter');
          await page.locator('summary').filter({hasText:'Native touch active'}).press('Enter');
          const releaseNativeTouch=page.getByRole('button',{name:'Release native touch control'});
          if(engine==='webkit') touchProof.separate_release_activation=await actualReleaseActivation(releaseNativeTouch);
          else await releaseNativeTouch.click();
          await eventually(async()=> (await status.getAttribute('aria-label')).includes('pointer control;'),'native touch separate grant released',[host,guest,client]);
          await details.locator(':scope > summary').press('Enter');
          const nativeCallbacks=[...client.log.matchAll(/actual wl_touch (?:down|up|frame|cancel|motion)/g)].length;
          await page.evaluate(()=>{touchSends.length=0;});
          await canvas.tap();
          await eventually(()=>client.log.includes('actual wl_pointer release count=2'),'actual post-release tap remains pointer emulation only',[host,guest,client]);
          assert.equal(await page.evaluate(()=>touchSends.length),0,'released native touch must not send touch events');
          assert.equal([...client.log.matchAll(/actual wl_touch (?:down|up|frame|cancel|motion)/g)].length,nativeCallbacks,'native client touch callback changed after separate release');
          touchProof.post_release_pointer_emulation_only=true;
        }else{
          assert.equal(await page.getByLabel('Native touch control token').isVisible(),false,'unnegotiated native touch must not expose control');
        }
        if(scrollMode) {
          // Real browser wheel over the actual image. Compute the exact
          // independent expectation from native DOM event readback, not from
          // application messages or whatever the client eventually receives.
          const box=await canvas.boundingBox();
          const imageScale=Math.min(box.width/96,box.height/64);
          const gapX=(box.width-96*imageScale)/2, gapY=(box.height-64*imageScale)/2;
          assert.ok(gapX>5||gapY>5,'fixture must expose a letterbox region for outside-image negative');
          const outside={x:box.x+(gapX>5?gapX/2:box.width/2),y:box.y+(gapX>5?box.height/2:gapY/2)};
          await page.mouse.move(outside.x,outside.y);
          await page.evaluate(()=>{nativeWheels.length=0;axisSends.length=0;});
          await page.mouse.wheel(0,80);
          await eventually(async()=>await page.evaluate(()=>nativeWheels.length>0),'native wheel outside image observed',[host,guest,client]);
          await delay(100);
          const outsideEvents=await page.evaluate(()=>nativeWheels.slice());
          assert.ok(outsideEvents.every(e=>e.isTrusted&&!e.defaultPrevented),'outside-image browser wheel should remain uncancelled');
          assert.equal(await page.evaluate(()=>axisSends.length),0,'outside-image wheel entered remote seat');
          const imageBox=await canvas.boundingBox();
          await page.mouse.move(imageBox.x+imageBox.width/2,imageBox.y+imageBox.height/2);
          await delay(100);
          await page.evaluate(()=>{nativeWheels.length=0;axisSends.length=0;});
          await page.mouse.wheel(0,80);
          await eventually(async()=>await page.evaluate(()=>nativeWheels.length>0),'native vertical wheel observed',[host,guest,client]);
          await delay(150);
          const initialCount=await page.evaluate(()=>nativeWheels.length);
          await page.mouse.wheel(40,0);
          await eventually(async()=>await page.evaluate(n=>nativeWheels.length>n,initialCount),'native horizontal wheel observed',[host,guest,client]);
          await delay(150);
          const native=await page.evaluate(()=>nativeWheels.slice());
          assert.ok(native.every(e=>e.isTrusted&&!e.ctrl&&!e.alt&&!e.meta));
          const normalize=(delta,mode,pageSize)=>Math.max(-256,Math.min(256,Math.round(delta*(mode===1?16:mode===2?pageSize:1))));
          const expectedMessages=native.flatMap(e=>{
            const m={horizontal:normalize(e.dx,e.mode,e.width),vertical:normalize(e.dy,e.mode,e.height)};
            const eligible=e.cancelable&&(m.horizontal!==0||m.vertical!==0);
            assert.equal(e.defaultPrevented,eligible,'browser event cancellation must correspond to independently eligible nonzero wheel input');
            return eligible?[m]:[];
          });
          const expectedAxes=expectedMessages.flatMap(e=>[...(e.horizontal?[['horizontal',e.horizontal]]:[]),...(e.vertical?[['vertical',e.vertical]]:[])]);
          assert.ok(expectedAxes.length>=2&&expectedAxes.every(([,v])=>v>0&&v<=256)&&expectedAxes.some(([a])=>a==='horizontal')&&expectedAxes.some(([a])=>a==='vertical'));
          assert.deepEqual(await page.evaluate(()=>axisSends.slice()),expectedMessages,'browser app must forward exactly independently normalized native deltas');
          // Atomic fixture-only expectation, established before observing
          // the client result. Client must receive exact ordered real axis
          // callbacks and release the previous buffer before cyan commit.
          await writeFile(axisExpectedPath+'.tmp',expectedAxes.map(([axis,value])=>axis+' '+value).join('\n')+'\n');
          await rename(axisExpectedPath+'.tmp',axisExpectedPath);
          const cyan=Array(4).fill([0,255,255,255]);
          await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(cyan),
            'exact ordered native browser axes matched real wl_pointer callbacks and caused client commit',[host,guest,client],30000);
          assert.ok(client.log.includes('exact ordered browser axis expectation matched actual wl_pointer callbacks; cyan commit'));
          assert.deepEqual(readAxes(),expectedAxes,'actual raw Wayland axis receipt must exactly match independently recorded browser values');
          scrollProof={requested:[[0,80],[40,0]],outside_image_native_events:outsideEvents,outside_image_remote_sends:0,native_events:native,expected_axes:expectedAxes,actual_client_axes:readAxes()};
          await screenshot(page,name+'-scroll-client-commit');
          if(keyboardMode) {
            await details.locator(':scope > summary').press('Enter');
            const keySummary=page.locator('summary').filter({hasText:'Keyboard control (optional)'});
            await keySummary.press('Enter');
            const keyField=page.getByLabel('Keyboard control token');
            const keyEnable=page.getByRole('button',{name:'Enable keyboard control'});
            await keyField.fill(seatToken);await keyEnable.click();
            await eventually(async()=>await keyEnable.isEnabled(),'pointer token refused for keyboard',[host,guest,client]);
            assert.equal(await keyField.inputValue(),'');
            assert.equal(await canvas.getAttribute('tabindex'),null);
            await keyField.fill(keyboardToken);await keyEnable.click();
            await eventually(async()=> (await status.getAttribute('aria-label')).includes('pointer, scroll and keyboard control'),'separate keyboard grant and focus',[host,guest,client]);
            assert.equal(await canvas.evaluate(c=>document.activeElement===c),true);
            await page.keyboard.press('a');
            const amber=Array(4).fill([255,191,0,255]);
            await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(amber),
              'real focused Wayland key press and release changed client pixels',[host,guest,client],30000);
            assert.ok(client.log.includes('actual focused wl_keyboard press/release triggered amber commit'));
            await screenshot(page,name+'-keyboard-client-commit');
            for(const theme of ['dark','light'])await checkTheme(theme,'keyboard',amber);
            await page.emulateMedia({colorScheme:'light'});
            assert.ok(await canvas.evaluate(c=>document.activeElement===c),'theme changes retain scoped real keyboard focus');
            // Deliberately exercise the real browser-owned shortcut only
            // after neutral screenshots; never suppress or clear selection.
            const beforeShortcut=await page.evaluate(()=>applicationSends);
            await page.keyboard.press('Control+a');
            const afterShortcut=await page.evaluate(()=>({sends:applicationSends,selectionLength:getSelection()?.toString().length||0}));
            assert.equal(afterShortcut.sends,beforeShortcut,'browser keyboard shortcut leaked into seat');
            shortcutReceipt={nativeSelectionLength:afterShortcut.selectionLength,remoteSendsUnchanged:true};
            await screenshot(page,name+'-keyboard-browser-shortcut-selection');
            await page.keyboard.down('b');
            await eventually(()=>client.log.includes('actual held-key down received'),'actual client held-key down before reset',[host,guest,client]);
            await page.keyboard.press('Escape');
            await page.keyboard.up('b');
            const purple=Array(4).fill([128,0,128,255]);
            await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(purple),
              'held key released and actual keyboard focus left on Escape',[host,guest,client],30000);
            assert.ok(client.log.includes('actual held key release and keyboard leave triggered purple commit'));
            assert.equal(await canvas.getAttribute('tabindex'),null);
            const beforeAfterKey=await page.evaluate(()=>applicationSends);
            await page.keyboard.press('a');
            assert.equal(await page.evaluate(()=>applicationSends),beforeAfterKey,'key sent after focus release');
            await screenshot(page,name+'-keyboard-release');
          }
          // Test the protected browser zoom gesture AFTER all causal frame
          // and keyboard assertions: Gecko may change actual browser zoom.
          const beforeProtected=await page.evaluate(()=>({events:nativeWheels.length,sends:axisSends.length}));
          const protectedResult=await canvas.evaluate(c=>{
            const event=new WheelEvent('wheel',{deltaY:80,ctrlKey:true,bubbles:true,cancelable:true});
            c.dispatchEvent(event);return event.defaultPrevented;
          });
          assert.equal(protectedResult,false,'Ctrl-wheel DOM modifier must remain uncancelled');
          const zoomBefore=await page.evaluate(()=>({width:innerWidth,dpr:devicePixelRatio,visualScale:visualViewport?.scale}));
          const zoomBox=await canvas.boundingBox();
          await page.mouse.move(zoomBox.x+zoomBox.width/2,zoomBox.y+zoomBox.height/2);
          await page.keyboard.down('Control');
          await page.mouse.wheel(0,80);
          await page.keyboard.up('Control');
          await delay(200);
          const protection=await page.evaluate(n=>({events:nativeWheels.slice(n.events),sends:axisSends.length}),beforeProtected);
          assert.equal(protection.sends,beforeProtected.sends,'browser protected zoom leaked scroll into seat');
          assert.ok(protection.events.every(e=>e.ctrl&&!e.defaultPrevented),'protected browser wheel event was cancelled');
          assert.deepEqual(readAxes(),expectedAxes,'protected browser zoom changed client axis receipt');
          const zoomAfter=await page.evaluate(()=>({width:innerWidth,dpr:devicePixelRatio,visualScale:visualViewport?.scale,scrollWidth:document.documentElement.scrollWidth}));
          assert.ok(zoomAfter.scrollWidth<=zoomAfter.width+1,'horizontal document overflow after native zoom');
          scrollProof.protected_zoom={synthetic_dom_default_prevented:protectedResult,native_events:protection.events,viewport_before:zoomBefore,viewport_after:zoomAfter,remote_axis_unchanged:true};
        }
        const release=page.getByRole('button',{name:'Release pointer control'});
        // Gecko native browser zoom changes CSS viewport coordinates without
        // updating Playwright's configured input viewport. Independently
        // verify the CSS hit target, then map to actual automation coordinates.
        // Require a trusted real pointer event delivered to the button.
        if(scrollProof?.protected_zoom && engine==='firefox' &&
            scrollProof.protected_zoom.viewport_after.width!==scrollProof.protected_zoom.viewport_before.width) {
          await release.scrollIntoViewIfNeeded();
          const hit=await release.evaluate(b=>{
            const r=b.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;
            globalThis.releaseNativeClick=null;
            b.addEventListener('click',e=>{
              globalThis.releaseNativeClick={trusted:e.isTrusted,targetIsButton:e.target===b,clientX:e.clientX,clientY:e.clientY};
            },{once:true,capture:true});
            return {x,y,cssWidth:innerWidth,cssHeight:innerHeight,
              hit:document.elementFromPoint(x,y)===b,visible:x>=0&&x<innerWidth&&y>=0&&y<innerHeight};
          });
          assert.ok(hit.hit&&hit.visible,'Release button not a real visible CSS hit target after browser zoom');
          const configured=page.viewportSize();
          const pointer={x:hit.x*configured.width/hit.cssWidth,y:hit.y*configured.height/hit.cssHeight};
          await page.mouse.click(pointer.x,pointer.y);
          const clickReceipt=await page.evaluate(()=>releaseNativeClick);
          assert.ok(clickReceipt?.trusted&&clickReceipt.targetIsButton,'browser-native click must reach Release, not an overlay');
          assert.ok(Math.abs(clickReceipt.clientX-hit.x)<=2&&Math.abs(clickReceipt.clientY-hit.y)<=2,'zoom-adjusted browser pointer did not reach independently hit-tested CSS coordinates');
          scrollProof.protected_zoom.release_hit={...hit,configured,pointer,clickReceipt};
        } else if(touchMode&&engine==='webkit') {
          touchProof.pointer_release_activation=await actualReleaseActivation(release);
        } else {
          await release.click();
        }
        await eventually(async()=> (await status.textContent()).includes('read-only'),
          'explicit pointer lease released',[host,guest,client]);
        assert.equal(await canvas.getAttribute('aria-label'),'Read-only Wayland frame stream');
        assert.equal(await seat.isVisible(),false,'release preserves collapsed disclosure');
        await details.locator(':scope > summary').press('Enter');
        assert.equal(await seat.isVisible(),true,'control credential available after explicit release through native disclosure');
        await details.locator(':scope > summary').press('Enter');
        const beforeRelease=await page.evaluate(()=>applicationSends);
        const releasedStage=await canvas.evaluate(c=>{
          const r=c.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;
          const actual=document.elementFromPoint(x,y);
          return {x,y,width:innerWidth,height:innerHeight,stageHit:c.parentElement.contains(actual)};
        });
        assert.ok(releasedStage.stageHit,'post-release native test targets actual viewer stage');
        const configuredViewport=page.viewportSize();
        const geckoZoom=engine==='firefox'&&scrollProof?.protected_zoom?.release_hit;
        await page.mouse.move(geckoZoom?releasedStage.x*configuredViewport.width/releasedStage.width:releasedStage.x,geckoZoom?releasedStage.y*configuredViewport.height/releasedStage.height:releasedStage.y);
        await page.mouse.wheel(0,80);
        assert.equal(await page.evaluate(()=>applicationSends),beforeRelease,'released pointer leaked scroll');
        if(scrollProof){await delay(100);assert.deepEqual(readAxes(),scrollProof.actual_client_axes,'actual client received axes after pointer release');scrollProof.post_release_client_axes_unchanged=true;}
      }
      await terminate(client);
      await eventually(()=>guest.exit,'actual guest window lifecycle end',[host],15000);
      assert.equal(guest.exit.code,0);
      await eventually(async()=> (await status.textContent()).includes('Stream closed'),
        'producer end revokes browser session',[host]);
      assert.equal(await canvas.evaluate(c=>c.getContext('2d').getImageData(c.width>>1,c.height>>1,1,1).data[3]),0,
        'old Wayland pixels persisted after producer disconnected');
      await screenshot(page,name+'-revoked');
      assert.deepEqual(errors,[]);
      profiles.push({device:name,first_pixels:yellow,second_pixels:quadrants,actual_xdg_shm_client:true,
        real_wl_buffer_release:true,producer_end_revoked:true,application_sends:await page.evaluate(()=>applicationSends), authenticated_pointer_seat:pointerMode,keyboard_seat:keyboardMode,authenticated_scroll_axes:scrollMode,live_stage_height_ratio:liveStageRatio,pointer_stage_height_ratio:pointerStageRatio,scroll_proof:scrollProof,theme_receipts:themes,density_receipt:densityReceipt,browser_shortcut_receipt:shortcutReceipt,native_touch_seat:touchMode,touch_proof:touchProof});
    } catch(error) {
      failures.push({device:name,error:String(error)});
      await screenshot(page,name+'-failure').catch(()=>{});
      await writeFile(join(output,`${engine}-wayland-${name}-failure.json`),JSON.stringify({
        error:String(error),pageErrors:errors,html:(await page.content().catch(()=> '')).replaceAll(token,'[redacted]').replaceAll(seatToken,'[redacted]').replaceAll(keyboardToken,'[redacted]').replaceAll(touchToken,'[redacted]'),
      },null,2)+'\n');
    } finally {
      await terminate(client);await terminate(guest);await terminate(host);
      // The token is ephemeral; nevertheless ensure it never enters artifacts.
      for(const [role,p] of Object.entries({host,guest,client})) if(p) {
        await writeFile(join(output,`${engine}-wayland-${name}-${role}.log`),
          p.log.replaceAll(token,'[redacted]').replaceAll(seatToken,'[redacted]').replaceAll(keyboardToken,'[redacted]').replaceAll(touchToken,'[redacted]'));
      }
      await context.close();await browser.close();await rm(run,{recursive:true,force:true});
    }
  }
  await writeFile(join(output,`${engine}-wayland-receipt.json`),JSON.stringify({
    engine,version,scope:'actual built Wawona product, real WawonaCore intermediary, real xdg-shell wl_shm client, actual Unix control/pool, authenticated browser'+(pointerMode?' with separately granted pointer-only seat':' read-only'),
    profiles,failures,actual_wayland_client:failures.length===0&&profiles.length===2,
    authenticated_wayland_seat:pointerMode&&failures.length===0&&profiles.length===2, authenticated_scroll_axes:scrollMode&&failures.length===0&&profiles.length===2, authenticated_keyboard:keyboardMode&&failures.length===0&&profiles.length===2, authenticated_native_touch:touchMode&&failures.length===0&&profiles.length===2, authenticated_native_touch_cancel:touchMode&&failures.length===0&&profiles.length===2&&profiles.every(p=>p.touch_proof?.cancel?.actual_client_cancel===true), authenticated_native_touch_motion:touchMotionMode&&failures.length===0&&profiles.length===2&&profiles.every(p=>p.touch_proof?.motion?.actual_client_motion===true), seat_scope:touchMode?'separately authenticated single native wl_touch contact and pointer emulation distinction; trusted held-contact cancellation via native pinned engine protocol; WPE post-cancel mouse/tap activation may be suppressed by test engine, trusted keyboard release demonstrated; no multitouch or physical device':keyboardMode?'left pointer, continuous axes, explicitly granted scoped physical-key subset; no IME or multitouch':scrollMode?'left pointer and continuous horizontal/vertical axis; no keyboard or multitouch':pointerMode?'left pointer press/release only; no keyboard, scroll or multitouch':'none',screenshots:receipts,
  },null,2)+'\n');
  assert.deepEqual(failures,[]);

