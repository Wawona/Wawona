// Actual built product, actual WawonaCore guest, actual xdg-shell wl_shm client,
// actual v2 Unix control/pool, and authenticated browser presentation.
// Default read-only verification; optional separately authenticated pointer proof.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { createHash, randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
const require = createRequire(import.meta.url);
const playwright = require('playwright');
const [origin, output, engine, hostPath, guestPath, clientPath] = process.argv.slice(2);
const pointerMode=process.env.WWN_WEB_POINTER_TEST==='1';
const scrollMode=process.env.WWN_WEB_SCROLL_TEST==='1';
const keyboardMode=process.env.WWN_WEB_KEYBOARD_TEST==='1';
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
const browser = await playwright[engine].launch();
try {
  for (const mobile of [false,true]) {
    const name = mobile ? 'phone' : 'desktop';
    const run = await mkdtemp(join(tmpdir(),'wawona-wayland-'));
    const runtime = join(run,'runtime');
    await mkdir(runtime,{mode:0o700});
    const control=join(run,'control.sock'), pool=join(run,'pool');
    const token = randomBytes(24).toString('hex');
    const seatToken = randomBytes(24).toString('hex');
    const keyboardToken=randomBytes(24).toString('hex');
    const context=await browser.newContext({viewport:mobile?{width:390,height:844}:{width:1100,height:760},hasTouch:mobile});
    const page=await context.newPage();
    const errors=[];
    const sockets=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('websocket',ws=>sockets.push(ws.url()));
    await page.addInitScript(()=>{
      const send=WebSocket.prototype.send;
      globalThis.applicationSends=0;
      WebSocket.prototype.send=function(...args){globalThis.applicationSends++;return send.apply(this,args);};
    });
    let host,guest,client;
    try {
      host=child(hostPath,['--control',control,'--pool',pool,'--ws','127.0.0.1:0',
        '--ws-session','apple-container','--ws-token',token,'--ws-allowed-origin',new URL(origin).origin,
        ...(pointerMode?['--ws-seat-grant','apple-container='+seatToken]:[]),...(keyboardMode?['--ws-keyboard-grant','apple-container='+keyboardToken]:[])]);
      const port=await eventually(()=>host.log.match(/ws listening ws:\/\/127\.0\.0\.1:(\d+)\/ws\/<session>/)?.[1],
        'actual host websocket listener',[host]);
      await eventually(()=>host.log.includes('listening control='),'actual Unix control listener',[host]);
      guest=child(guestPath,['--control',control,'--pool',pool,'--runtime-dir',runtime,...(pointerMode?['--pointer-seat']:[]),...(scrollMode?['--scroll-seat']:[]),...(keyboardMode?['--keyboard-seat']:[])]);
      await eventually(()=>guest.log.includes('scope=one-cpu-surface '+(keyboardMode?'pointer-scroll-keyboard-opt-in':scrollMode?'pointer-scroll-opt-in':pointerMode?'pointer-opt-in':'read-only')),'actual Wawona Wayland socket',[host,guest],30000);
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
      const details=page.locator('details').filter({has:page.locator('summary',{hasText:'Bridge connection'})});
      assert.equal(await details.getAttribute('open'),null,'connection details should collapse on authentication');
      assert.equal(await password.isVisible(),false,'empty session credential should be hidden while live');
      await details.locator('summary').press('Enter');
      assert.equal(await url.isVisible(),true,'native disclosure should reveal the connection details');
      await details.locator('summary').press('Enter');
      assert.equal(await url.isVisible(),false);
      const stageRatio=()=>canvas.evaluate(c=>c.getBoundingClientRect().height/innerHeight);
      // The probe is supplied only the dedicated Wayland socket, not a bridge pool path.
      client=child(clientPath,[],{...process.env,XDG_RUNTIME_DIR:runtime,WAYLAND_DISPLAY:'wawona-web-0'});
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
      if (!pointerMode) assert.ok(liveStageRatio>=0.55,'read-only client stage must retain at least 55% of viewport height');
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
      if(pointerMode) {
        const enable=page.getByRole('button',{name:'Enable pointer control'});
        const seat=page.getByLabel('Pointer control token');
        await seat.fill(token);
        await enable.click();
        await eventually(async()=>await enable.isEnabled(),'viewer token refused as control grant',[host,guest,client]);
        assert.equal(await status.textContent(),'Live (read-only)');
        assert.equal(await seat.inputValue(),'');
        assert.equal(JSON.stringify(await sample()),JSON.stringify(quadrants));
        await seat.fill(seatToken);
        await enable.click();
        await eventually(async()=> (await status.textContent()).includes(scrollMode?'pointer and scroll control; keyboard unavailable':'pointer control; keyboard unavailable'),
          'authenticated pointer lease acknowledged',[host,guest,client]);
        assert.equal(await seat.isVisible(),false,'control credential field should hide after grant');
        pointerStageRatio=await stageRatio();
        assert.ok(pointerStageRatio>=0.5,'active pointer client stage must retain at least half the viewport height');
        await screenshot(page,name+'-pointer-enabled');
        if(mobile) await canvas.tap(); else await canvas.click();
        const magenta=Array(4).fill([255,0,255,255]);
        await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(magenta),
          'actual Wayland pointer press and release caused client commit',[host,guest,client],30000);
        assert.ok(client.log.includes('actual wl_pointer press/release triggered magenta commit'));
        await screenshot(page,name+'-pointer-client-commit');
        if(scrollMode) {
          // Actual emulated browser wheel over the image, plus protected
          // browser zoom gesture. Only the real wl_pointer axis should change client pixels.
          const box=await canvas.boundingBox();
          await page.mouse.move(box.x+box.width/2,box.y+box.height/2);
          await delay(100);
          let before=await page.evaluate(()=>applicationSends);
          await page.keyboard.down('Control');
          await page.mouse.wheel(0,80);
          await page.keyboard.up('Control');
          await delay(100);
          assert.equal(await page.evaluate(()=>applicationSends),before,'browser zoom gesture leaked into remote seat');
          await page.mouse.wheel(0,80);
          await delay(150);
          await page.mouse.wheel(40,0);
          const cyan=Array(4).fill([0,255,255,255]);
          await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(cyan),
            'real wl_pointer horizontal and vertical axes caused client commit',[host,guest,client],30000);
          assert.ok(client.log.includes('actual wl_pointer axis horizontal=40 vertical=80 triggered cyan commit'));
          await screenshot(page,name+'-scroll-client-commit');
          if(keyboardMode) {
            const keyDetails=page.locator('details').filter({has:page.locator('summary',{hasText:'Keyboard control (optional)'})});
            await keyDetails.locator('summary').press('Enter');
            const keyField=page.getByLabel('Keyboard control token');
            const keyEnable=page.getByRole('button',{name:'Enable keyboard control'});
            await keyField.fill(seatToken);await keyEnable.click();
            await eventually(async()=>await keyEnable.isEnabled(),'pointer token refused for keyboard',[host,guest,client]);
            assert.equal(await keyField.inputValue(),'');
            assert.equal(await canvas.getAttribute('tabindex'),null);
            await keyField.fill(keyboardToken);await keyEnable.click();
            await eventually(async()=> (await status.textContent()).includes('pointer, scroll and keyboard control'),'separate keyboard grant and focus',[host,guest,client]);
            assert.equal(await canvas.evaluate(c=>document.activeElement===c),true);
            const beforeShortcut=await page.evaluate(()=>applicationSends);
            await page.keyboard.press('Control+a');
            assert.equal(await page.evaluate(()=>applicationSends),beforeShortcut,'browser keyboard shortcut leaked into seat');
            await page.keyboard.press('a');
            const amber=Array(4).fill([255,191,0,255]);
            await eventually(async()=>JSON.stringify(await sample())===JSON.stringify(amber),
              'real focused Wayland key press and release changed client pixels',[host,guest,client],30000);
            assert.ok(client.log.includes('actual focused wl_keyboard press/release triggered amber commit'));
            await screenshot(page,name+'-keyboard-client-commit');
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
        }
        await page.getByRole('button',{name:'Release pointer control'}).click();
        await eventually(async()=> (await status.textContent()).includes('read-only'),
          'explicit pointer lease released',[host,guest,client]);
        assert.equal(await canvas.getAttribute('aria-label'),'Read-only Wayland frame stream');
        assert.equal(await seat.isVisible(),true,'control credential available after explicit release');
        const beforeRelease=await page.evaluate(()=>applicationSends);
        await page.mouse.wheel(0,80);
        assert.equal(await page.evaluate(()=>applicationSends),beforeRelease,'released pointer leaked scroll');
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
        real_wl_buffer_release:true,producer_end_revoked:true,application_sends:await page.evaluate(()=>applicationSends), authenticated_pointer_seat:pointerMode,keyboard_seat:keyboardMode,authenticated_scroll_axes:scrollMode,live_stage_height_ratio:liveStageRatio,pointer_stage_height_ratio:pointerStageRatio});
    } catch(error) {
      failures.push({device:name,error:String(error)});
      await screenshot(page,name+'-failure').catch(()=>{});
      await writeFile(join(output,`${engine}-wayland-${name}-failure.json`),JSON.stringify({
        error:String(error),pageErrors:errors,html:(await page.content().catch(()=> '')).replaceAll(token,'[redacted]').replaceAll(seatToken,'[redacted]').replaceAll(keyboardToken,'[redacted]'),
      },null,2)+'\n');
    } finally {
      await terminate(client);await terminate(guest);await terminate(host);
      // The token is ephemeral; nevertheless ensure it never enters artifacts.
      for(const [role,p] of Object.entries({host,guest,client})) if(p) {
        await writeFile(join(output,`${engine}-wayland-${name}-${role}.log`),
          p.log.replaceAll(token,'[redacted]').replaceAll(seatToken,'[redacted]').replaceAll(keyboardToken,'[redacted]'));
      }
      await context.close();await rm(run,{recursive:true,force:true});
    }
  }
  await writeFile(join(output,`${engine}-wayland-receipt.json`),JSON.stringify({
    engine,version:browser.version(),scope:'actual built Wawona product, real WawonaCore intermediary, real xdg-shell wl_shm client, actual Unix control/pool, authenticated browser'+(pointerMode?' with separately granted pointer-only seat':' read-only'),
    profiles,failures,actual_wayland_client:failures.length===0&&profiles.length===2,
    authenticated_wayland_seat:pointerMode&&failures.length===0&&profiles.length===2, authenticated_scroll_axes:scrollMode&&failures.length===0&&profiles.length===2, authenticated_keyboard:keyboardMode&&failures.length===0&&profiles.length===2, seat_scope:keyboardMode?'left pointer, continuous axes, explicitly granted scoped physical-key subset; no IME or multitouch':scrollMode?'left pointer and continuous horizontal/vertical axis; no keyboard or multitouch':pointerMode?'left pointer press/release only; no keyboard, scroll or multitouch':'none',screenshots:receipts,
  },null,2)+'\n');
  assert.deepEqual(failures,[]);
} finally {await browser.close();}
