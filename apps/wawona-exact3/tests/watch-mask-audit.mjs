#!/usr/bin/env bun
// Mathematical round-watch & flat-tire mask DOM geometry + functional completeness audit.
// Diagnostic mask only (not a hardware claim).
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
        const headerBtns = [...document.querySelectorAll('[data-testid="wawona-machines-header"] button')].map(b => {
          const r = b.getBoundingClientRect();
          const corners = [[r.left, r.top], [r.right, r.top], [r.left, r.bottom], [r.right, r.bottom]];
          const maxDist = Math.max(...corners.map(([x, y]) => Math.hypot(x - R, y - R)));
          return { id: b.dataset.testid, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), maxDist: Math.round(maxDist * 10) / 10, R, insideCircle: maxDist <= R + 0.5 };
        });
        const controls = ['scope-all', 'scope-pinned', 'machine-options'].map(tid => {
          const el = document.querySelector('[data-testid="' + tid + '"]');
          if (!el) return null;
          const r = el.getBoundingClientRect();
          const cx = r.left + r.width / 2;
          const cy = r.top + r.height / 2;
          const centerDist = Math.hypot(cx - R, cy - R);
          return { id: tid, x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height), centerDist: Math.round(centerDist * 10) / 10, hitInsideCircle: centerDist <= R - 2 };
        });
        const rows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(el => {
          const r = el.getBoundingClientRect();
          const cx = r.left + r.width / 2;
          const cy = r.top + r.height / 2;
          return { id: el.dataset.testid, y: Math.round(r.top), bottom: Math.round(r.bottom), h: Math.round(r.height), centerInsideCircle: Math.hypot(cx - R, cy - R) <= R - 2 };
        });
        const fullyVisibleRows = rows.filter(r => r.y >= 0 && r.bottom <= ${size}).length;
        const maxRowGap = rows.length >= 2 ? Math.max(...rows.slice(1).map((r, i) => r.y - rows[i].bottom)) : 0;
        return {
          size: ${size},
          hOverflow: document.documentElement.scrollWidth > ${size} + 1,
          headerBtns,
          controls,
          rowCount: rows.length,
          fullyVisibleRows,
          maxRowGap,
          firstRow: rows[0] || null,
          rows,
        };
      })()`,
    });
    const val = geom.result.value;
    assert.equal(val.hOverflow, false, `${size}: horizontal overflow`);
    assert.equal(val.headerBtns.length, 3, `${size}: expected 3 header buttons`);
    for (const b of val.headerBtns) {
      assert.equal(b.insideCircle, true, `${size}: button ${b.id} clips circular rim: ${JSON.stringify(b)}`);
    }
    for (const c of val.controls) {
      assert.ok(c && c.hitInsideCircle, `${size}: watch filter control missing or outside circle: ${JSON.stringify(c)}`);
    }
    assert.ok(val.firstRow && val.firstRow.bottom <= size, `${size}: first row must fit completely above bottom edge: ${JSON.stringify(val.firstRow)}`);
    assert.ok(val.firstRow.centerInsideCircle, `${size}: first row center must be inside circle`);
    assert.ok(val.maxRowGap <= 8, `${size}: unexpected large gap between machine rows: ${val.maxRowGap}px`);
    checks.push(val);
  }

  // Verify 184x224 rectangular wrapping + filter/scope interaction + settings icons
  await send('Emulation.setDeviceMetricsOverride', { width: 184, height: 224, deviceScaleFactor: 2, mobile: true });
  await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
  await wait(700);
  const rectCheck = await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `(() => {
      const apple = document.querySelector('[data-testid="wwn.machines.row.apple-container"] [data-testid="wwn.machines.match-name"]');
      const firstRow = document.querySelector('[data-testid="wwn.machines.row.apple-container"]');
      const r = firstRow ? firstRow.getBoundingClientRect() : null;
      return {
        hOverflow: document.documentElement.scrollWidth > 185,
        appleText: apple ? apple.textContent : '',
        appleWrapped: apple ? apple.getBoundingClientRect().height > 20 : false,
        firstRowBottom: r ? Math.round(r.bottom) : 999,
      };
    })()`,
  });
  const rv = rectCheck.result.value;
  assert.equal(rv.hOverflow, false, `184x224: horizontal overflow`);
  assert.equal(rv.appleText, 'Apple Container', `184x224: expected Apple Container text`);
  assert.ok(rv.firstRowBottom <= 224, `184x224: first row clipped`);

  // Verify All/Pinned scope toggle works on watch
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="scope-pinned"]')?.click()` });
  await wait(300);
  const pinnedCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
  assert.ok(pinnedCount >= 1 && pinnedCount < 4, `watch scope-pinned expected filtered rows, got ${pinnedCount}`);
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="scope-all"]')?.click()` });
  await wait(300);

  // Verify Settings opens on watch and Display/Graphics have canonical icons (svg rendered)
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-settings-open"]')?.click()` });
  await wait(400);
  const settingsCheck = await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `(() => {
      const display = document.querySelector('[data-testid="settings-section-display"]');
      const graphics = document.querySelector('[data-testid="settings-section-graphics"]');
      return {
        displayHasSvg: !!(display && display.querySelector('svg')),
        graphicsHasSvg: !!(graphics && graphics.querySelector('svg')),
        displayH: display ? Math.round(display.getBoundingClientRect().height) : 0,
      };
    })()`,
  });
  assert.equal(settingsCheck.result.value.displayHasSvg, true, 'watch Settings Display row missing icon');
  assert.equal(settingsCheck.result.value.graphicsHasSvg, true, 'watch Settings Graphics row missing icon');

  console.log(JSON.stringify({ ok: true, rect: rv, pinnedCount, settings: settingsCheck.result.value, checks }));
  ws.close();
} finally {
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
