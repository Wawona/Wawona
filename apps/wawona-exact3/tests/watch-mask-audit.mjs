#!/usr/bin/env bun
// Strict full-rectangle watch mask DOM geometry + functional completeness audit.
// Diagnostic mask only (not a hardware claim).
// Checks ALL 4 corners of header buttons, density (firstRow above midpoint),
// scroll-to-last reachability inside circle/flat-tire safe area, and menu actions.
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
  for (const prof of [
    { name: 'round-192', w: 192, h: 192, shape: 'circle', chin: 0 },
    { name: 'round-227', w: 227, h: 227, shape: 'circle', chin: 0 },
    { name: 'flat-tire-240', w: 240, h: 240, shape: 'flat-tire', chin: 22 },
  ]) {
    await send('Emulation.setDeviceMetricsOverride', { width: prof.w, height: prof.h, deviceScaleFactor: 2, mobile: true });
    await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
    await wait(700);
    const geom = await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const W = ${prof.w}, H = ${prof.h}, R = W / 2, CHIN = ${prof.chin};
        const pointSafe = (x, y) => {
          if (x < -0.5 || y < -0.5 || x > W + 0.5 || y > H - CHIN + 0.5) return false;
          return Math.hypot(x - R, y - R) <= R + 0.5;
        };
        const rectInfo = (el) => {
          const r = el.getBoundingClientRect();
          const corners = [[r.left, r.top], [r.right, r.top], [r.left, r.bottom], [r.right, r.bottom]];
          const maxDist = Math.max(...corners.map(([x, y]) => Math.hypot(x - R, y - R)));
          return {
            id: el.dataset.testid || el.tagName,
            x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height),
            bottom: Math.round(r.bottom),
            maxDist: Math.round(maxDist * 10) / 10, R,
            allCornersSafe: corners.every(([x, y]) => pointSafe(x, y)),
          };
        };
        const headerBtns = [...document.querySelectorAll('[data-testid="machine-add"], [data-testid="watch-actions-open"]')]
          .filter(b => b.getBoundingClientRect().width > 0)
          .map(rectInfo);
        const rows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(el => ({
          ...rectInfo(el),
          text: el.textContent.trim(),
        }));
        const fullyVisibleRows = rows.filter(r => r.y >= 0 && r.bottom <= H - CHIN).length;
        const maxRowGap = rows.length >= 2 ? Math.max(...rows.slice(1).map((r, i) => r.y - rows[i].bottom)) : 0;
        return {
          name: ${JSON.stringify(prof.name)},
          hOverflow: document.documentElement.scrollWidth > W + 1,
          headerBtns,
          rowCount: rows.length,
          fullyVisibleRows,
          maxRowGap,
          firstRow: rows[0] || null,
          rows,
        };
      })()`,
    });
    const val = geom.result.value;
    assert.equal(val.hOverflow, false, `${prof.name}: horizontal overflow`);
    assert.equal(val.headerBtns.length, 2, `${prof.name}: expected single 2-button watch header (Add + Menu)`);
    for (const b of val.headerBtns) {
      assert.equal(b.allCornersSafe, true, `${prof.name}: header button ${b.id} clips shape boundary: ${JSON.stringify(b)}`);
    }
    assert.ok(val.firstRow, `${prof.name}: missing first machine row`);
    assert.ok(val.firstRow.y < prof.h / 2, `${prof.name}: first row starts below vertical midpoint (${val.firstRow.y} >= ${prof.h / 2})`);
    assert.ok(val.firstRow.bottom <= prof.h - prof.chin, `${prof.name}: first row bottom clipped`);
    assert.ok(val.maxRowGap <= 8, `${prof.name}: unexpected row gap ${val.maxRowGap}px`);

    // Scroll to bottom and verify last row can be brought cleanly into viewport above chin
    await send('Runtime.evaluate', {
      expression: `(() => {
        const sc = document.querySelector('[data-testid="wawona-machines"]');
        if (sc) sc.scrollTop = sc.scrollHeight;
      })()`,
    });
    await wait(250);
    const lastRow = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const el = document.querySelector('[data-testid="wwn.machines.row.laptop"]');
        if (!el) return null;
        const r = el.getBoundingClientRect();
        return { y: Math.round(r.top), bottom: Math.round(r.bottom), h: Math.round(r.height), visibleAboveChin: r.top >= 0 && r.bottom <= ${prof.h - prof.chin} };
      })()`,
    })).result.value;
    assert.ok(lastRow && lastRow.visibleAboveChin, `${prof.name}: last machine row not reachable above chin after scroll: ${JSON.stringify(lastRow)}`);
    val.lastRowAfterScroll = lastRow;
    checks.push(val);
  }

  // 184x224 rectangular wrapping + menu actions (All/Pinned/Sort/Tag/Search/Settings) + Settings scroll-to-last
  await send('Emulation.setDeviceMetricsOverride', { width: 184, height: 224, deviceScaleFactor: 2, mobile: true });
  await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
  await wait(700);
  const rectCheck = (await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `(() => {
      const apple = document.querySelector('[data-testid="wwn.machines.row.apple-container"] [data-testid="wwn.machines.match-name"]');
      const firstRow = document.querySelector('[data-testid="wwn.machines.row.apple-container"]');
      const r = firstRow ? firstRow.getBoundingClientRect() : null;
      return {
        hOverflow: document.documentElement.scrollWidth > 185,
        appleText: apple ? apple.textContent : '',
        appleWrapped: apple ? apple.getBoundingClientRect().height > 20 : false,
        firstRowY: r ? Math.round(r.top) : 999,
        firstRowBottom: r ? Math.round(r.bottom) : 999,
      };
    })()`,
  })).result.value;
  assert.equal(rectCheck.hOverflow, false, '184x224: horizontal overflow');
  assert.equal(rectCheck.appleText, 'Apple Container', '184x224: expected Apple Container');
  assert.ok(rectCheck.firstRowY < 112, `184x224: first row starts below midpoint (${rectCheck.firstRowY})`);

  // Open watch overflow menu and verify every functional action is present
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-actions-open"]')?.click()` });
  await wait(250);
  const menuItems = (await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `[...document.querySelectorAll('#catalog-options button')].map(b => b.dataset.testid)`,
  })).result.value;
  for (const tid of ['watch-search-open', 'watch-settings-open', 'scope-all', 'scope-pinned', 'machine-sort-name', 'machine-direction-asc', 'machine-tag-all']) {
    assert.ok(menuItems.includes(tid), `watch menu missing ${tid}`);
  }
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="scope-pinned"]')?.click()` });
  await wait(300);
  const pinnedCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
  assert.equal(pinnedCount, 2, `watch Pinned filter expected 2 rows, got ${pinnedCount}`);
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-actions-open"]')?.click()` });
  await wait(200);
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="scope-all"]')?.click()` });
  await wait(200);

  // Open Settings from menu, verify canonical SVG icons + scroll to last row
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-actions-open"]')?.click()` });
  await wait(200);
  await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-settings-open"]')?.click()` });
  await wait(400);
  await send('Runtime.evaluate', { expression: `const s = document.querySelector('[data-testid="wawona-settings"]'); if (s) s.scrollTop = s.scrollHeight;` });
  await wait(250);
  const settingsCheck = (await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `(() => {
      const display = document.querySelector('[data-testid="settings-section-display"]');
      const graphics = document.querySelector('[data-testid="settings-section-graphics"]');
      const last = document.querySelector('[data-testid="settings-section-dependencies"]');
      const lr = last ? last.getBoundingClientRect() : null;
      return {
        displayHasSvg: !!(display && display.querySelector('svg')),
        graphicsHasSvg: !!(graphics && graphics.querySelector('svg')),
        lastRowBottom: lr ? Math.round(lr.bottom) : 999,
        lastRowReachable: !!(lr && lr.top >= 0 && lr.bottom <= 224),
      };
    })()`,
  })).result.value;
  assert.equal(settingsCheck.displayHasSvg, true, 'watch Settings Display missing icon');
  assert.equal(settingsCheck.graphicsHasSvg, true, 'watch Settings Graphics missing icon');
  assert.equal(settingsCheck.lastRowReachable, true, `watch Settings last row not reachable: ${JSON.stringify(settingsCheck)}`);

  console.log(JSON.stringify({ ok: true, rect: rectCheck, menuItemCount: menuItems.length, pinnedCount, settings: settingsCheck, checks }));
  ws.close();
} finally {
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
