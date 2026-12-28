#!/usr/bin/env bun
// Strict full-rectangle watch mask DOM geometry + real CDP menu/search/collection alignment audit.
// Diagnostic mask only (not a hardware claim).
// Usage: bun apps/wawona-exact3/tests/watch-mask-audit.mjs <pubDir> [shotOutDir] [exactServeMjs] [chromeBin]
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { spawn } from 'node:child_process';

const DEFAULT_CHROME =
  process.env.CHROME_BIN ||
  '/Users/8amps/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const DEFAULT_SERVE =
  process.env.EXACT_SERVE_MJS ||
  '/Users/8amps/Wawona-agent-coordination/antigravity-web-3TDUHB/exact/web/serve/serve.mjs';

const [, , pubDir, shotOutDir = '', serveMjs = DEFAULT_SERVE, chromeBin = DEFAULT_CHROME] = process.argv;
if (!pubDir) {
  console.error('usage: bun watch-mask-audit.mjs <pubDir> [shotOutDir] [serveMjs] [chromeBin]');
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

  async function saveShot(name) {
    if (!shotOutDir) return;
    const { data } = await send('Page.captureScreenshot', { format: 'png' });
    fs.writeFileSync(path.join(shotOutDir, name), Buffer.from(data, 'base64'));
  }

  const checks = [];
  for (const prof of [
    { name: 'round-192', w: 192, h: 192, chin: 0 },
    { name: 'round-227', w: 227, h: 227, chin: 0 },
    { name: 'flat-tire-240', w: 240, h: 240, chin: 22 },
  ]) {
    await send('Emulation.setDeviceMetricsOverride', { width: prof.w, height: prof.h, deviceScaleFactor: 2, mobile: true });
    await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
    await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
    await wait(700);

    const geom = (await send('Runtime.evaluate', {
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
            x: Math.round(r.left * 10) / 10, y: Math.round(r.top * 10) / 10,
            w: Math.round(r.width * 10) / 10, h: Math.round(r.height * 10) / 10,
            bottom: Math.round(r.bottom * 10) / 10,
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
    })).result.value;

    assert.equal(geom.hOverflow, false, `${prof.name}: horizontal overflow`);
    assert.equal(geom.headerBtns.length, 2, `${prof.name}: expected single 2-button watch header`);
    for (const b of geom.headerBtns) {
      assert.equal(b.allCornersSafe, true, `${prof.name}: header button ${b.id} clips shape boundary: ${JSON.stringify(b)}`);
    }
    assert.ok(geom.firstRow && geom.firstRow.y < prof.h / 2, `${prof.name}: first row below midpoint`);
    assert.ok(geom.maxRowGap <= 8, `${prof.name}: unexpected row gap ${geom.maxRowGap}px`);

    // Open full-screen watch overflow view (no floating popover!)
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-actions-open"]')?.click()` });
    await wait(300);
    const menuCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const W = ${prof.w}, H = ${prof.h}, R = W / 2;
        const screen = document.querySelector('[data-testid="watch-actions-screen"]');
        const items = [...document.querySelectorAll('[data-testid="watch-actions-screen"] button')].map(b => {
          const r = b.getBoundingClientRect();
          return { id: b.dataset.testid, x: Math.round(r.left), w: Math.round(r.width), h: Math.round(r.height), fitsW: r.left >= -0.5 && r.right <= W + 0.5 };
        });
        const back = document.querySelector('[data-testid="watch-actions-back"]');
        const br = back ? back.getBoundingClientRect() : null;
        const backSafe = br ? [[br.left, br.top], [br.right, br.top], [br.left, br.bottom], [br.right, br.bottom]].every(([x, y]) => Math.hypot(x - R, y - R) <= R + 0.5) : false;
        return {
          hasScreen: !!screen,
          hasFloatingPopover: !!document.querySelector('#catalog-options:popover-open'),
          itemCount: items.length,
          allFitWidth: items.every(i => i.fitsW),
          backSafe,
          firstItem: items[0] || null,
        };
      })()`,
    })).result.value;
    assert.equal(menuCheck.hasScreen, true, `${prof.name}: missing watch-actions-screen`);
    assert.equal(menuCheck.hasFloatingPopover, false, `${prof.name}: floating popover must not open on watch`);
    assert.equal(menuCheck.allFitWidth, true, `${prof.name}: menu item overflows viewport width`);
    assert.equal(menuCheck.backSafe, true, `${prof.name}: watch-actions-back clips circular rim`);
    await saveShot(`${prof.name}-menu.png`);

    // Tap Search from watch-actions-screen -> verify single toolbar, no duplicate close x, first result y < 85
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-search-open"]')?.click()` });
    await wait(300);
    const searchCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const input = document.querySelector('[data-testid="machines-search"]');
        const addBtn = document.querySelector('[data-testid="machine-add"]');
        const closeBtn = document.querySelector('[data-testid="watch-search-close"]');
        const first = document.querySelector('[data-testid^="wwn.machines.row."]');
        const ir = input ? input.getBoundingClientRect() : null;
        const fr = first ? first.getBoundingClientRect() : null;
        const cr = closeBtn ? closeBtn.getBoundingClientRect() : null;
        return {
          hasInput: !!input,
          addHiddenDuringSearch: !addBtn || addBtn.getBoundingClientRect().width === 0,
          closeBtnCount: document.querySelectorAll('[data-testid="watch-search-close"]').length,
          inputY: ir ? Math.round(ir.top) : 999,
          firstResultY: fr ? Math.round(fr.top) : 999,
          closeRight: cr ? Math.round(cr.right) : 0,
          inputLeft: ir ? Math.round(ir.left) : 0,
        };
      })()`,
    })).result.value;
    assert.equal(searchCheck.hasInput, true, `${prof.name}: search input missing`);
    assert.equal(searchCheck.addHiddenDuringSearch, true, `${prof.name}: extra [+] toolbar band must hide during search`);
    assert.equal(searchCheck.closeBtnCount, 1, `${prof.name}: expected single close/back button`);
    assert.ok(searchCheck.firstResultY < 85, `${prof.name}: search first result too low (y=${searchCheck.firstResultY})`);
    await saveShot(`${prof.name}-search.png`);

    // Real keyboard typing "Linux" via CDP Input.insertText
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="machines-search"]')?.focus()` });
    await wait(100);
    await send('Input.insertText', { text: 'Linux' });
    await wait(350);
    const typedCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const rows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.textContent.replace(/\\n/g, ''));
        return {
          query: document.querySelector('[data-testid="machines-search"]')?.value,
          rows,
          hasSpaceInDesktopLinux: rows.some(t => t.includes('Desktop Linux')),
        };
      })()`,
    })).result.value;
    assert.equal(typedCheck.query, 'Linux', `${prof.name}: query mismatch`);
    assert.ok(typedCheck.rows.length >= 1, `${prof.name}: Linux query returned 0 rows`);
    assert.equal(typedCheck.hasSpaceInDesktopLinux, true, `${prof.name}: MatchName lost whitespace in ${JSON.stringify(typedCheck.rows)}`);
    await saveShot(`${prof.name}-search-linux.png`);

    // Close search returns to Machines with 4 rows
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-search-close"]')?.click()` });
    await wait(300);
    const afterCloseCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
    assert.equal(afterCloseCount, 4, `${prof.name}: closing search expected 4 rows, got ${afterCloseCount}`);

    // Scroll-to-last reachability on Machines
    await send('Runtime.evaluate', { expression: `const sc = document.querySelector('[data-testid="wawona-machines"]'); if (sc) sc.scrollTop = sc.scrollHeight;` });
    await wait(200);
    const lastRow = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const el = document.querySelector('[data-testid="wwn.machines.row.laptop"]');
        if (!el) return null;
        const r = el.getBoundingClientRect();
        return { y: Math.round(r.top), bottom: Math.round(r.bottom), visibleAboveChin: r.top >= 0 && r.bottom <= ${prof.h - prof.chin} };
      })()`,
    })).result.value;
    assert.ok(lastRow && lastRow.visibleAboveChin, `${prof.name}: last machine row not reachable above chin`);

    // Collection geometry parity: Machines vs Settings first row x, width, height within <= 1px
    const mRow = geom.firstRow;
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-actions-open"]')?.click()` });
    await wait(250);
    await send('Runtime.evaluate', { expression: `document.querySelector('[data-testid="watch-settings-open"]')?.click()` });
    await wait(350);
    const sGeom = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const d = document.querySelector('[data-testid="settings-section-display"]');
        const g = document.querySelector('[data-testid="settings-section-graphics"]');
        const dr = d ? d.getBoundingClientRect() : null;
        return {
          displayRect: dr ? { x: Math.round(dr.left * 10) / 10, w: Math.round(dr.width * 10) / 10, h: Math.round(dr.height * 10) / 10 } : null,
          displayHasSvg: !!(d && d.querySelector('svg')),
          graphicsHasSvg: !!(g && g.querySelector('svg')),
        };
      })()`,
    })).result.value;
    assert.equal(sGeom.displayHasSvg, true, `${prof.name}: Settings Display missing icon`);
    assert.equal(sGeom.graphicsHasSvg, true, `${prof.name}: Settings Graphics missing icon`);
    const dx = Math.abs(mRow.x - sGeom.displayRect.x);
    const dw = Math.abs(mRow.w - sGeom.displayRect.w);
    const dh = Math.abs(mRow.h - sGeom.displayRect.h);
    assert.ok(dx <= 1 && dw <= 1 && dh <= 1, `${prof.name}: collection geometry mismatch dx=${dx} dw=${dw} dh=${dh} (M=${JSON.stringify(mRow)} S=${JSON.stringify(sGeom.displayRect)})`);
    await saveShot(`${prof.name}-settings.png`);

    checks.push({
      name: prof.name,
      headerBtns: geom.headerBtns,
      firstRowY: geom.firstRow.y,
      fullyVisibleRows: geom.fullyVisibleRows,
      maxRowGap: geom.maxRowGap,
      menuCheck,
      searchCheck,
      typedCheck,
      collectionDelta: { dx, dw, dh },
      lastRowAfterScroll: lastRow,
    });
  }

  console.log(JSON.stringify({ ok: true, checks }));
  ws.close();
} finally {
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
