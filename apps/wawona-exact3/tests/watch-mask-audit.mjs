#!/usr/bin/env bun
// Strict watch mask geometry + REAL CDP touch/wheel/keyboard interaction audit.
// Diagnostic mask only (not a hardware claim). Zero programmatic .click() or scrollTop=.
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

  function navGeometry(id, width, height, chin) {
    const back = document.querySelector('[data-testid="' + id + '"]');
    const title = back?.parentElement?.querySelector('h1,[role="heading"]');
    const glyph = back?.querySelector('svg');
    if (!back || !title || !glyph) return { safe: false, centered: false };
    const br = back.getBoundingClientRect(), gr = glyph.getBoundingClientRect();
    const range = document.createRange(); range.selectNodeContents(title);
    const tr = range.getBoundingClientRect();
    const r = Math.min(br.width, br.height) / 2, cx = br.left + br.width/2, cy = br.top + br.height/2;
    const R = width/2;
    const within = Math.hypot(cx-R, cy-height/2)+r <= R+0.5 && cy+r <= height-chin;
    const hit = (x,y) => back.contains(document.elementFromPoint(x,y));
    const inner = Array.from({length:64},(_,i)=>i*Math.PI/32).every(t=>hit(cx+(r-1)*Math.cos(t),cy+(r-1)*Math.sin(t)));
    const cornersExcluded = [[br.left+0.5,br.top+0.5],[br.right-0.5,br.top+0.5],[br.left+0.5,br.bottom-0.5],[br.right-0.5,br.bottom-0.5]].every(([x,y])=>!hit(x,y));
    const delta = (tr.left+tr.right)/2-R;
    const titleSafe = [[tr.left,tr.top],[tr.right,tr.top],[tr.left,tr.bottom],[tr.right,tr.bottom]].every(([x,y])=>Math.hypot(x-R,y-height/2)<=R+0.5 && y<=height-chin);
    const titleFits = tr.left >= title.getBoundingClientRect().left-0.5 && tr.right <= title.getBoundingClientRect().right+0.5;
    const noOverlap = tr.left >= br.right-0.5 || tr.top >= br.bottom-0.5;
    return {safe: within && inner && cornersExcluded && br.width >= 31.9 && br.height >= 31.9,
      centered: Math.abs(delta) <= 0.75 && titleSafe && titleFits && noOverlap, titleSafe, titleFits, noOverlap, delta, width:br.width,height:br.height,cx,cy,r,within,inner,cornersExcluded};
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
        const maxRowGap = rows.length >= 2 ? Math.max(...rows.slice(1).map((r, i) => r.y - rows[i].bottom)) : 0;
        return {
          hOverflow: document.documentElement.scrollWidth > W + 1,
          headerBtns,
          rowCount: rows.length,
          maxRowGap,
          firstRow: rows[0] || null,
          rowOrder: rows.map(r => r.id),
        };
      })()`,
    })).result.value;

    assert.equal(geom.hOverflow, false, `${prof.name}: horizontal overflow`);
    assert.equal(geom.headerBtns.length, 2, `${prof.name}: expected 2-button watch header`);
    for (const b of geom.headerBtns) {
      assert.equal(b.allCornersSafe, true, `${prof.name}: header button ${b.id} clips shape boundary: ${JSON.stringify(b)}`);
    }
    assert.ok(geom.firstRow && geom.firstRow.y < prof.h / 2, `${prof.name}: first row below midpoint`);
    assert.ok(geom.maxRowGap <= 8, `${prof.name}: unexpected row gap ${geom.maxRowGap}px`);

    // 1. Real CDP wheel scroll down on Machines -> verify last row reachable above chin
    await wheel(prof.w / 2, prof.h / 2, 120, 4);
    const machinesScrollAfterDown = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const sc = document.querySelector('[data-testid="wawona-machines"]');
        const el = document.querySelector('[data-testid="wwn.machines.row.laptop"]');
        const r = el ? el.getBoundingClientRect() : null;
        return {
          scrollTop: sc ? Math.round(sc.scrollTop) : 0,
          lastRow: r ? { y: Math.round(r.top), bottom: Math.round(r.bottom), visibleAboveChin: r.top >= 0 && r.bottom <= ${prof.h - prof.chin} } : null,
        };
      })()`,
    })).result.value;
    assert.ok(machinesScrollAfterDown.lastRow && machinesScrollAfterDown.lastRow.visibleAboveChin, `${prof.name}: last machine row not reachable via wheel scroll`);

    // 2. Scroll back up via wheel so watch-actions-open is visible, then tap -> verify Options starts at scrollTop === 0!
    await wheel(prof.w / 2, prof.h / 2, -160, 4);
    await tap('[data-testid="watch-actions-open"]');
    const menuCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const W = ${prof.w}, R = W / 2;
        const sc = document.querySelector('[data-testid="watch-actions-scroll"]');
        const back = document.querySelector('[data-testid="watch-actions-back"]');
        const br = back ? back.getBoundingClientRect() : null;
        const items = [...document.querySelectorAll('[data-testid="watch-actions-screen"] button')].map(b => {
          const r = b.getBoundingClientRect();
          return { id: b.dataset.testid, w: Math.round(r.width), fitsW: r.left >= -0.5 && r.right <= W + 0.5 };
        });
        return {
          hasIsolatedScroll: !!sc,
          optionsScrollTop: sc ? Math.round(sc.scrollTop) : -1,
          hasFloatingPopover: !!document.querySelector('#catalog-options:popover-open'),
          itemCount: items.length,
          allFitWidth: items.every(i => i.fitsW),
          backRect: br ? {x: br.left,y:br.top,w:br.width,h:br.height} : null,
        };
      })()`,
    })).result.value;
    assert.equal(menuCheck.hasIsolatedScroll, true, `${prof.name}: missing isolated Options scroll container`);
    assert.equal(menuCheck.optionsScrollTop, 0, `${prof.name}: Options inherited non-zero scrollTop=${menuCheck.optionsScrollTop}`);
    assert.equal(menuCheck.hasFloatingPopover, false, `${prof.name}: floating popover must not open on watch`);
    assert.equal(menuCheck.allFitWidth, true, `${prof.name}: menu item overflows viewport width`);
    const optionsNav = (await send('Runtime.evaluate',{returnByValue:true,expression:`(${navGeometry.toString()})("watch-actions-back",${prof.w},${prof.h},${prof.chin})`})).result.value;
    assert.ok(optionsNav.safe && optionsNav.centered, `${prof.name}: Options navigation shape or display-center alignment ${JSON.stringify(optionsNav)}`);
    await saveShot(`${prof.name}-menu.png`);

    // 3. Test real tap Pinned only -> asserts pinnedCount === 2
    await tap('[data-testid="scope-pinned"]');
    const pinnedCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
    assert.equal(pinnedCount, 2, `${prof.name}: Pinned only expected 2 rows, got ${pinnedCount}`);

    // 4. Test real tap All machines -> restores 4 rows
    await tap('[data-testid="watch-actions-open"]');
    await tap('[data-testid="scope-all"]');
    const allCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
    assert.equal(allCount, 4, `${prof.name}: All machines expected 4 rows, got ${allCount}`);

    // 5. Test real tap Search -> single toolbar, no duplicate x, real typing Linux, empty state, close
    await tap('[data-testid="watch-actions-open"]');
    await tap('[data-testid="watch-search-open"]');
    const searchCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const addBtn = document.querySelector('[data-testid="machine-add"]');
        const first = document.querySelector('[data-testid^="wwn.machines.row."]');
        return {
          addHiddenDuringSearch: !addBtn || addBtn.getBoundingClientRect().width === 0,
          closeBtnCount: document.querySelectorAll('[data-testid="watch-search-close"]').length,
          firstResultY: first ? Math.round(first.getBoundingClientRect().top) : 999,
        };
      })()`,
    })).result.value;
    assert.equal(searchCheck.addHiddenDuringSearch, true, `${prof.name}: extra [+] band visible during search`);
    assert.equal(searchCheck.closeBtnCount, 1, `${prof.name}: expected 1 close button`);
    assert.ok(searchCheck.firstResultY < 85, `${prof.name}: first result too low (y=${searchCheck.firstResultY})`);
    await saveShot(`${prof.name}-search.png`);

    await tap('[data-testid="machines-search"]');
    await send('Input.insertText', { text: 'Linux' });
    await wait(350);
    const typedCheck = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const rows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.textContent.replace(/\\n/g, ''));
        return { query: document.querySelector('[data-testid="machines-search"]')?.value, rows, hasSpace: rows.some(t => t.includes('Desktop Linux')) };
      })()`,
    })).result.value;
    assert.equal(typedCheck.query, 'Linux');
    assert.equal(typedCheck.hasSpace, true, `${prof.name}: MatchName lost space: ${JSON.stringify(typedCheck.rows)}`);
    await saveShot(`${prof.name}-search-linux.png`);

    // Empty state via real typing
    await send('Input.insertText', { text: 'zzznomatch' });
    await wait(300);
    const hasEmpty = (await send('Runtime.evaluate', { returnByValue: true, expression: `!!document.querySelector('[data-testid="machines-empty-search"]')` })).result.value;
    assert.equal(hasEmpty, true, `${prof.name}: missing empty-search state`);

    // Close search returns to Machines with 4 rows
    await tap('[data-testid="watch-search-close"]');
    const afterCloseCount = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
    assert.equal(afterCloseCount, 4, `${prof.name}: closing search expected 4 rows`);

    // 6. Test Options -> Settings -> collection parity (<=1px) + wheel scroll to last row (Dependencies) + back
    const mRow = geom.firstRow;
    await tap('[data-testid="watch-actions-open"]');
    await tap('[data-testid="watch-settings-open"]');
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
    const settingsNav = (await send('Runtime.evaluate',{returnByValue:true,expression:`(${navGeometry.toString()})("watch-settings-back",${prof.w},${prof.h},${prof.chin})`})).result.value;
    assert.ok(settingsNav.safe && settingsNav.centered, `${prof.name}: Settings navigation shape or display-center alignment ${JSON.stringify(settingsNav)}`);
    await saveShot(`${prof.name}-settings.png`);
    assert.equal(sGeom.displayHasSvg, true, `${prof.name}: Display missing icon`);
    assert.equal(sGeom.graphicsHasSvg, true, `${prof.name}: Graphics missing icon`);
    const dx = Math.abs(mRow.x - sGeom.displayRect.x);
    const dw = Math.abs(mRow.w - sGeom.displayRect.w);
    const dh = Math.abs(mRow.h - sGeom.displayRect.h);
    assert.ok(dx <= 1 && dw <= 1 && dh <= 1, `${prof.name}: collection parity failed dx=${dx} dw=${dw} dh=${dh}`);

    await wheel(prof.w / 2, prof.h / 2, 160, 6);
    const lastSettings = (await send('Runtime.evaluate', {
      returnByValue: true,
      expression: `(() => {
        const el = document.querySelector('[data-testid="settings-section-dependencies"]');
        const r = el ? el.getBoundingClientRect() : null;
        return r ? { y: Math.round(r.top), bottom: Math.round(r.bottom), visibleAboveChin: r.top >= 0 && r.bottom <= ${prof.h - prof.chin} } : null;
      })()`,
    })).result.value;
    assert.ok(lastSettings && lastSettings.visibleAboveChin, `${prof.name}: Settings last row (Dependencies) not reachable via wheel scroll: ${JSON.stringify(lastSettings)}`);

    // Back from Settings to Machines
    await tap('[data-testid="watch-settings-back"]');
    const backToMachines = (await send('Runtime.evaluate', { returnByValue: true, expression: `document.querySelectorAll('[data-testid^="wwn.machines.row."]').length` })).result.value;
    assert.equal(backToMachines, 4, `${prof.name}: Settings back failed`);

    checks.push({
      name: prof.name,
      headerBtns: geom.headerBtns,
      firstRowY: geom.firstRow.y,
      maxRowGap: geom.maxRowGap,
      menuCheck,
      optionsNav,
      settingsNav,
      pinnedCount,
      allCount,
      searchCheck,
      typedCheck,
      hasEmpty,
      collectionDelta: { dx, dw, dh },
      lastRowAfterWheel: machinesScrollAfterDown.lastRow,
      lastSettingsAfterWheel: lastSettings,
    });
  }

  // 7. Restored 184x224 rectangular wrapping check + Sort order change check
  await send('Emulation.setDeviceMetricsOverride', { width: 184, height: 224, deviceScaleFactor: 2, mobile: true });
  await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await send('Page.navigate', { url: `http://127.0.0.1:${servePort}/` });
  await wait(700);
  const rectCheck = (await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `(() => {
      const apple = document.querySelector('[data-testid="wwn.machines.row.apple-container"] [data-testid="wwn.machines.match-name"]');
      const r = document.querySelector('[data-testid="wwn.machines.row.apple-container"]')?.getBoundingClientRect();
      const order = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(e => e.dataset.testid);
      const range = document.createRange();
      if (apple) range.selectNodeContents(apple);
      const textRects = [...range.getClientRects()];
      const fullyReadable = !!r && !!apple && textRects.length > 0 &&
        textRects.every(t => t.left >= r.left - 1 && t.right <= r.right + 1 &&
          t.top >= r.top - 1 && t.bottom <= r.bottom + 1) &&
        apple.scrollWidth <= apple.clientWidth + 1 && apple.scrollHeight <= apple.clientHeight + 1;
      return {
        hOverflow: document.documentElement.scrollWidth > 185,
        appleText: apple ? apple.textContent : '',
        appleWrapped: apple ? apple.getBoundingClientRect().height > 20 : false,
        fullyReadable,
        firstRowY: r ? Math.round(r.top) : 999,
        order,
      };
    })()`,
  })).result.value;
  assert.equal(rectCheck.hOverflow, false, '184x224: horizontal overflow');
  assert.equal(rectCheck.appleText, 'Apple Container');
  assert.equal(rectCheck.fullyReadable, true, '184x224: full name must fit or wrap without clipping');
  assert.ok(rectCheck.firstRowY < 112, `184x224: first row below midpoint (${rectCheck.firstRowY})`);

  await send('Emulation.setDeviceMetricsOverride', { width: 160, height: 192, deviceScaleFactor: 2, mobile: true });
  await wait(350);
  const tight = (await send('Runtime.evaluate', { returnByValue: true, expression: `(() => {
    const a = document.querySelector('[data-testid="wwn.machines.row.apple-container"] [data-testid="wwn.machines.match-name"]');
    const row = document.querySelector('[data-testid="wwn.machines.row.apple-container"]')?.getBoundingClientRect();
    const range = document.createRange(); if (a) range.selectNodeContents(a);
    const rects = [...range.getClientRects()]; const lineYs = new Set(rects.map(t=>Math.round(t.top)));
    return {text:a?.textContent, lines:lineYs.size, unclipped:!!row && rects.length>0 && rects.every(t=>t.left>=row.left-1&&t.right<=row.right+1&&t.bottom<=row.bottom+1)};
  })()` })).result.value;
  assert.equal(tight.text, 'Apple Container');
  assert.ok(tight.lines >= 2 && tight.unclipped, '160px narrow name must wrap without clipping');
  await send('Emulation.setDeviceMetricsOverride', { width: 184, height: 224, deviceScaleFactor: 2, mobile: true });
  await wait(250);

  // Scroll down inside Options via real wheel and tap Descending to prove sort changes row order!
  await tap('[data-testid="watch-actions-open"]');
  await wheel(92, 120, 140, 2);
  await tap('[data-testid="machine-direction-desc"]');
  const descOrder = (await send('Runtime.evaluate', {
    returnByValue: true,
    expression: `[...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(e => e.dataset.testid)`,
  })).result.value;
  assert.equal(descOrder.length, 4, `Sort Descending expected 4 machine rows, got ${JSON.stringify(descOrder)}`);
  assert.notDeepEqual(descOrder, rectCheck.order, `Sort Descending did not change order: ${JSON.stringify(descOrder)}`);

  console.log(JSON.stringify({ ok: true, rect: rectCheck, descOrder, checks }));
  ws.close();
} finally {
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
