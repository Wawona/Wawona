// Verification for the real local/wawona-present web module and Rust bridge.
// The Rust test example below feeds a synthetic BGRA marker into the production
// WsHub (no Unix control socket required). This is transport proof, NOT actual Wayland client proof.
// Usage: NODE_PATH=<playwright installation> node browser-present.mjs
//   <browser_fixture example binary> <evidence dir> [chromium|firefox|webkit]
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { randomBytes, createHash } from 'node:crypto';

const require = createRequire(import.meta.url);
const playwright = require('playwright');
const [bridgeArg, evidenceArg, engine = 'chromium'] = process.argv.slice(2);
if (!bridgeArg || !evidenceArg || !['chromium', 'firefox', 'webkit'].includes(engine)) {
  throw new Error('Expected bridge binary, evidence directory, and browser engine');
}
const bridge = resolve(bridgeArg);
const evidence = resolve(evidenceArg);
const session = 'apple-container';
const token = randomBytes(24).toString('hex');
await mkdir(evidence, { recursive: true });

const moduleSource = await readFile(new URL('../modules/wawona-present/web/index.js', import.meta.url));
const fixture = `<!DOCTYPE html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Wawona presentation module transport fixture</title></head>
<body style="margin:0"><main style="height:100dvh"><div id="mount"></div></main>
<script type="module">
import {create, setProps, destroy} from '/module.js';
const handle = create('wayland-present', document.querySelector('#mount'), {machineId:'${session}',host:'example.org',port:'22'});
globalThis.switchMachine = () => setProps(handle, {machineId:'different'});
globalThis.destroySurface = () => destroy(handle);
</script></body></html>`;
const http = createServer((req, res) => {
  if (req.url === '/module.js') {
    res.writeHead(200, { 'content-type': 'application/javascript' }).end(moduleSource);
  } else if (req.url === '/') {
    res.writeHead(200, { 'content-type': 'text/html' }).end(fixture);
  } else {
    res.writeHead(404).end();
  }
});
http.listen(0, '127.0.0.1');
await once(http, 'listening');
const pageUrl = `http://127.0.0.1:${http.address().port}/`;
const host = spawn(bridge, [], {
  env: { ...process.env, WAWONA_WS_TOKEN: token },
  stdio: ['pipe', 'pipe', 'pipe'],
});
let log = '';
host.stderr.on('data', b => { log += b; });
host.stdout.on('data', b => { log += b; });
let endpoint;
let browser;
const receipts = [];
const delay = ms => new Promise(r => setTimeout(r, ms));
async function eventually(predicate, label) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    const result = await predicate();
    if (result) return result;
    await delay(25);
  }
  throw new Error(`Timeout: ${label}`);
}
async function screenshot(page, name) {
  const file = `${engine}-${name}.png`;
  const bytes = await page.screenshot({ path: join(evidence, file) });
  receipts.push({ file, sha256: createHash('sha256').update(bytes).digest('hex'), bytes: bytes.length });
}
async function frame(seq, bgra) {
  host.stdin.write([seq, ...bgra].join(' ') + '\n');
  await eventually(() => log.includes(`accepted ${seq}`), 'synthetic frame accepted');
}

try {
  endpoint = await eventually(() => log.match(/ws listening ws:\/\/127\.0\.0\.1:(\d+)\/ws\/<session>/)?.[1], 'Rust bridge listener');
  await frame(1, [0, 0, 255, 255]);  // synthetic red
  const opts = engine === 'chromium' && process.env.CHROMIUM_PATH
    ? { executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox', '--disable-dev-shm-usage'] }
    : {};
  browser = await playwright[engine].launch({ headless: true, ...opts });
  const test = async (name, viewport, mobile) => {
    const ctx = await browser.newContext({ viewport, hasTouch: mobile });
    const page = await ctx.newPage();
    const errors = [];
    const sockets = [];

    page.on('pageerror', e => errors.push(e.message));
    page.on('websocket', ws => {
      sockets.push(ws.url());

    });
    await page.addInitScript(() => {
      const send = WebSocket.prototype.send;
      globalThis.applicationSends = 0;
      WebSocket.prototype.send = function (...args) {
        globalThis.applicationSends += 1;
        return send.apply(this, args);
      };
    });
    await page.goto(pageUrl);
    const status = page.getByRole('status');
    const url = page.getByLabel('Bridge WebSocket URL');
    const password = page.getByLabel('Session token');
    const connect = page.getByRole('button', { name: 'Connect', exact: true });
    await url.waitFor();
    assert.match(await url.inputValue(), /127\.0\.0\.1:8090/);
    assert.equal(await password.getAttribute('type'), 'password');
    const proper = `ws://127.0.0.1:${endpoint}/ws/${session}`;

    // Never transmit a token to plain remote WS or a mismatched session.
    await password.fill(token);
    await url.fill('ws://example.org:22/ws/' + session);
    await connect.click();
    await eventually(async () => (await status.textContent()).includes('wss://'), 'reject insecure URL');
    assert.equal(sockets.length, 0);
    await url.fill(proper + '?token=unsafe-query');
    await connect.click();
    await eventually(async () => (await status.textContent()).includes('never in the URL'), 'reject query secret');
    assert.equal(sockets.length, 0);
    await url.fill(proper.replace(session, 'different'));
    await connect.click();
    await eventually(async () => (await status.textContent()).includes('match the selected'), 'reject wrong session URL');
    assert.equal(sockets.length, 0);

    await url.fill(proper);
    await password.fill('incorrect-test-token-12345');
    await connect.click();
    await eventually(async () => (await status.textContent()).includes('authentication failed'), 'server rejects wrong token');
    assert.equal(await password.inputValue(), '');
    const canvas = page.getByRole('img', { name: 'Read-only Wayland frame stream' });
    const pixel = () => canvas.evaluate(c => Array.from(c.getContext('2d').getImageData(c.width >> 1, c.height >> 1, 1, 1).data));
    assert.deepEqual(await pixel(), [0, 0, 0, 0]);
    await screenshot(page, name + '-disconnected');

    await password.fill(token);
    if (mobile) await connect.tap(); else await password.press('Enter');
    await eventually(async () => (await status.textContent()) === 'Live (read-only)', 'authenticated real bridge frame');
    await eventually(async () => JSON.stringify(await pixel()) === '[255,0,0,255]', 'decoded red pixel');
    assert.equal(await password.inputValue(), '');
    assert.ok(sockets.every(s => !s.includes(token) && !s.includes('?')));
    assert.equal(await canvas.getAttribute('tabindex'), null);
    await screenshot(page, name + '-live');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    assert.ok((await canvas.boundingBox()).height > viewport.height / 2, 'canvas did not fill available viewport');

    const before = Number(await canvas.getAttribute('data-frame-count'));
    await frame(name === 'desktop' ? 2 : 4, [255, 0, 0, 255]);  // blue
    await eventually(async () => Number(await canvas.getAttribute('data-frame-count')) > before, 'fresh frame');
    await eventually(async () => JSON.stringify(await pixel()) === '[0,0,255,255]', 'decoded blue pixel');
    await page.setViewportSize({ width: viewport.width + 40, height: viewport.height + 30 });
    await eventually(async () => JSON.stringify(await pixel()) === '[0,0,255,255]', 'retained frame on resize');
    await canvas.click({ force: true });
    await page.keyboard.press('a');
    assert.equal(await page.evaluate(() => applicationSends), 0, 'read-only viewer sent input frames');
    if (name === 'desktop' && process.env.WWN_TEST_KEEPALIVE === '1') {
      // Survive longer than the production 30s read timeout without app input.
      await delay(35000);
      assert.equal(await status.textContent(), 'Live (read-only)');
      assert.equal(await page.evaluate(() => applicationSends), 0);
    }
    await page.evaluate(() => switchMachine());
    await eventually(async () => (await status.textContent()).includes('Machine changed'), 'disconnect on session change');
    assert.deepEqual(await pixel(), [0,0,0,0], 'stale frame leaked to new session');
    assert.equal(await password.inputValue(), '');
    await page.evaluate(() => destroySurface());
    assert.equal(await page.locator('#mount').textContent(), '');
    assert.deepEqual(errors, []);
    await ctx.close();
    await frame(name === 'desktop' ? 3 : 5, [0, 0, 255, 255]);
  };
  await test('desktop', { width: 1100, height: 760 }, false);
  await test('phone', { width: 390, height: 844 }, true);
  await writeFile(join(evidence, `${engine}-receipt.json`), JSON.stringify({
    engine, version: browser.version(), module_sha256: createHash('sha256').update(moduleSource).digest('hex'),
    bridge_sha256: createHash('sha256').update(await readFile(bridge)).digest('hex'),
    scope: 'Actual Rust bridge + real browser + production presentation module; synthetic WsHub producer only; Unix control socket not exercised',
    checks: ['session token refusal', 'URL and session validation', 'authenticated red/blue decode',
      'resize retains frame', 'mobile touch and desktop keyboard connection', 'zero input transmission',
      'machine switch clears pixels and secret', 'no JS errors'],
    screenshots: receipts, actual_wayland_client: false, authenticated_wayland_seat: false,
    idle_keepalive_35s: process.env.WWN_TEST_KEEPALIVE === '1',
  }, null, 2) + '\n');
  console.log(`${engine}: browser presentation transport checks passed`);
} finally {
  await browser?.close();
  host.stdin.end();
  host.kill();
  http.close();
}
