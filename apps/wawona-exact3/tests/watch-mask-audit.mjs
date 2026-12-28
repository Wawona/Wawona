#!/usr/bin/env bun
// Mathematical round-watch mask DOM geometry assertion for Wawona Exact 3 Web.
// Usage: bun apps/wawona-exact3/tests/watch-mask-audit.mjs <pubDir> [exactServeMjs] [chromeBin]
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';

const DEFAULT_CHROME =
  process.env.CHROME_BIN ||
  '/Users/8amps/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const DEFAULT_SERVE =
  process.env.EXACT_SERVE_MJS ||
  '/Users/8amps/Wawona-agent-coordination/antigravity-web-3TDUHB/exact/web/serve/serve.mjs';

const [, , pubDir, serveMjs = DEFAULT_SERVE, chromeBin = DEFAULT_CHROME] = process.argv;
if (!pubDir) {
  console.error('usage: bun watch-mask-audit.mjs <pubDir> [serveMjs] [chromeBin]');
  process.exit(2);
}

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

  const checks = [];
  for (const size of [192, 227, 240]) {
    await send('Emulation.setDeviceMetricsOverride', { width: size, height: size, deviceScaleFactor: 2, mobile: true });
    await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
    await wait(700);
    const geom = await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const R = ${size} / 2;
        const btns = [...document.querySelectorAll('[data-testid="wawona-machines-header"] button')].map(b => {
          const r = b.getBoundingClientRect();
          const corners = [[r.left, r.top], [r.right, r.top], [r.left, r.bottom], [r.right, r.bottom]];
          const maxDist = Math.max(...corners.map(([x, y]) => Math.hypot(x - R, y - R)));
          return { id: b.dataset.testid, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), maxDist: Math.round(maxDist * 10) / 10, R, insideCircle: maxDist <= R + 0.5 };
        });
        const first = document.querySelector('[data-testid="wwn.machines.row.apple-container"]');
        const fr = first ? first.getBoundingClientRect() : null;
        return {
          size: ${size},
          hOverflow: document.documentElement.scrollWidth > ${size} + 1,
          headerBtns: btns,
          firstRow: fr ? { y: Math.round(fr.top), bottom: Math.round(fr.bottom), h: Math.round(fr.height) } : null,
        };
      })()`,
    });
    const val = geom.result.value;
    assert.equal(val.hOverflow, false, `${size}: horizontal overflow`);
    assert.equal(val.headerBtns.length, 3, `${size}: expected 3 header buttons`);
    for (const b of val.headerBtns) {
      assert.equal(b.insideCircle, true, `${size}: button ${b.id} clips circular rim: ${JSON.stringify(b)}`);
    }
    assert.ok(val.firstRow && val.firstRow.bottom <= size, `${size}: first row must fit completely above bottom edge: ${JSON.stringify(val.firstRow)}`);
    checks.push(val);
  }
  console.log(JSON.stringify({ ok: true, checks }));
  ws.close();
} finally {
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
