#!/usr/bin/env bun
// Strict headless Chromium CDP visual and interaction audit runner for Wawona Exact 3 Web.
// Exits nonzero if ANY mandatory assertion fails.
// Usage:
//   bun apps/wawona-exact3/tests/web-visual-audit.mjs <pubDir> <outDir> [exactServeMjs] [chromeBin]
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const DEFAULT_CHROME =
  process.env.CHROME_BIN ||
  '/Users/8amps/Library/Caches/ms-playwright/chromium_headless_shell-1259/chrome-headless-shell-mac-arm64/chrome-headless-shell';
const DEFAULT_SERVE =
  process.env.EXACT_SERVE_MJS ||
  '/Users/8amps/Wawona-agent-coordination/antigravity-web-3TDUHB/exact/web/serve/serve.mjs';

const [, , pubDir, outDir, serveMjs = DEFAULT_SERVE, chromeBin = DEFAULT_CHROME] = process.argv;
if (!pubDir || !outDir) {
  console.error('usage: bun web-visual-audit.mjs <pubDir> <outDir> [serveMjs] [chromeBin]');
  process.exit(2);
}

await mkdir(outDir, { recursive: true });

const servePort = 18741 + Math.floor(Math.random() * 200);
const cdpPort = 19222 + Math.floor(Math.random() * 200);

const server = spawn('bun', [serveMjs, '--publication', pubDir, '--port', String(servePort)], {
  stdio: ['ignore', 'pipe', 'pipe'],
});
const serverErr = [];
server.stderr.on('data', (d) => serverErr.push(d.toString()));

const chrome = spawn(
  chromeBin,
  [
    `--remote-debugging-port=${cdpPort}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-background-networking',
    '--disable-component-update',
    '--disable-sync',
    '--mute-audio',
    '--use-gl=angle',
    '--use-angle=swiftshader',
    'about:blank',
  ],
  { stdio: ['ignore', 'pipe', 'pipe'] },
);

const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForUrl(url, tries = 80) {
  for (let i = 0; i < tries; i++) {
    try {
      const r = await fetch(url);
      if (r.ok) return r;
    } catch {}
    await wait(100);
  }
  throw new Error(`timeout waiting for ${url}; server stderr=${serverErr.join('')}`);
}

class CDP {
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    this.consoleErrors = [];
    this.pageErrors = [];
    ws.onmessage = (ev) => {
      const msg = JSON.parse(ev.data);
      if (msg.id) {
        const p = this.pending.get(msg.id);
        if (p) {
          this.pending.delete(msg.id);
          if (msg.error) p.reject(new Error(JSON.stringify(msg.error)));
          else p.resolve(msg.result);
        }
      } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
        this.consoleErrors.push(msg.params.args.map((a) => a.value ?? a.description ?? '').join(' '));
      } else if (msg.method === 'Runtime.exceptionThrown') {
        this.pageErrors.push(
          msg.params.exceptionDetails?.exception?.description ||
            msg.params.exceptionDetails?.text ||
            'unknown exception',
        );
      }
    };
  }
  send(method, params = {}) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expression) {
    const r = await this.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (r.exceptionDetails) {
      throw new Error(`${r.exceptionDetails.text} ${r.exceptionDetails.exception?.description || ''}`);
    }
    return r.result?.value;
  }
  async mustClick(selector) {
    const ok = await this.eval(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return false;
      el.click();
      return true;
    })()`);
    assert.equal(ok, true, `required element missing for click: ${selector}`);
    await wait(300);
  }
}

async function shot(cdp, filename) {
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
  const buf = Buffer.from(data, 'base64');
  await writeFile(join(outDir, filename), buf);
  return buf.length;
}

async function setViewport(cdp, width, height, scheme = 'light') {
  const isTouch = width < 600;
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 2,
    mobile: isTouch,
  });
  await cdp.send('Emulation.setTouchEmulationEnabled', {
    enabled: isTouch,
    maxTouchPoints: isTouch ? 5 : 1,
  });
  await cdp.send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-color-scheme', value: scheme }],
  });
  await wait(250);
}

async function pressKey(cdp, key, code, windowsVirtualKeyCode) {
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode });
  await wait(120);
}

async function clearAndTypeSearch(cdp, text) {
  await cdp.eval(`(() => {
    const s = document.querySelector('[data-testid="machines-search"]');
    if (!s) throw new Error('machines-search missing');
    s.focus();
    s.select();
  })()`);
  await pressKey(cdp, 'Backspace', 'Backspace', 8);
  if (text) {
    await cdp.send('Input.insertText', { text });
  }
  await wait(350);
  return await cdp.eval(`({
    value: document.querySelector('[data-testid="machines-search"]')?.value ?? null,
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
    hasEmpty: !!document.querySelector('[data-testid="machines-empty"], [data-testid="machines-empty-search"]'),
  })`);
}

async function auditDom(cdp) {
  return await cdp.eval(`(() => {
    const q = (s) => document.querySelector(s);
    const rect = (el) => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
    };
    const parseRgb = (s) => {
      const m = /rgba?\\((\\d+),\\s*(\\d+),\\s*(\\d+)/.exec(s || '');
      return m ? [+m[1], +m[2], +m[3]] : null;
    };
    const relLum = (rgb) => {
      const [r, g, b] = rgb.map(v => {
        const c = v / 255;
        return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const contrast = (fg, bg) => {
      const a = parseRgb(fg), b = parseRgb(bg);
      if (!a || !b) return null;
      const l1 = relLum(a), l2 = relLum(b);
      return Math.round(((Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)) * 100) / 100;
    };
    const add = q('[data-testid="machine-add"]');
    const settings = q('[data-testid="toolbar-settings"]');
    const sidebar = q('[data-testid="wawona-machines-sidebar"]');
    const bottomBar = q('[data-testid="wawona-bottom-bar"]');
    const scopeAll = q('[data-testid="scope-all"]');
    const firstRow = q('[data-testid^="wwn.machines.row."]');
    const allRows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')];
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const unnamedVisibleButtons = [...document.querySelectorAll('button')].filter(b => {
      const style = getComputedStyle(b);
      if (style.display === 'none' || style.visibility === 'hidden' || b.offsetParent === null) return false;
      return !(b.getAttribute('aria-label') || b.textContent || b.getAttribute('title') || '').trim();
    }).length;
    const bodyBg = getComputedStyle(document.body).backgroundColor;
    const addBg = add ? getComputedStyle(add).backgroundColor : null;
    const addColor = add ? getComputedStyle(add).color : null;
    return {
      url: location.href,
      viewport: { vw, vh, scrollW: document.documentElement.scrollWidth, hOverflow: document.documentElement.scrollWidth > vw + 1 },
      add: add ? { rect: rect(add), bg: addBg, color: addColor, contrast: contrast(addColor, addBg), styleAttr: add.getAttribute('data-exact-button-style') } : null,
      scopeAll: scopeAll ? { rect: rect(scopeAll) } : null,
      scopeGroup: rect(q('[role="radiogroup"][aria-label="Machines scope"]')),
      sidebarTop: sidebar ? Math.round(sidebar.getBoundingClientRect().top) : null,
      sidebarHeight: sidebar ? Math.round(sidebar.getBoundingClientRect().height) : null,
      hasBottomBar: !!bottomBar,
      settings: settings ? { rect: rect(settings), label: settings.getAttribute('aria-label') } : null,
      addLeftOfSettings: !!(add && settings && add.getBoundingClientRect().left < settings.getBoundingClientRect().left),
      selectsCount: document.querySelectorAll('select').length,
      hasFilterMenuBtn: !!q('[data-testid="machine-options"]'),
      rowCount: allRows.length,
      rowIds: allRows.map(r => r.dataset.testid),
      firstRow: firstRow ? { id: firstRow.dataset.testid, rect: rect(firstRow), visibleInViewport: firstRow.getBoundingClientRect().top < vh && firstRow.getBoundingClientRect().bottom > 0 } : null,
      unnamedVisibleButtons,
      bodyBg,
      scheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
      browserVersion: navigator.userAgent,
      activeTag: document.activeElement?.tagName,
      activeTestId: document.activeElement?.dataset?.testid || null,
    };
  })()`);
}

let ws;
const checks = [];
const record = (name, ok, detail) => checks.push({ name, ok, detail });

try {
  await waitForUrl(`http://127.0.0.1:${servePort}/`);
  const targets = await (await waitForUrl(`http://127.0.0.1:${cdpPort}/json/list`)).json();
  const page = targets.find((t) => t.type === 'page') || targets[0];
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((res, rej) => {
    ws.onopen = res;
    ws.onerror = rej;
  });
  const cdp = new CDP(ws);
  await cdp.send('Page.enable');
  await cdp.send('Runtime.enable');
  await cdp.send('Log.enable');

  const url = `http://127.0.0.1:${servePort}/`;
  await setViewport(cdp, 1280, 800, 'light');
  await cdp.send('Page.navigate', { url });
  await wait(1200);

  const report = { url, captures: {}, interactions: {}, checks, consoleErrors: [], pageErrors: [] };
  const viewports = [
    ['phone-320-light', 320, 568, 'light'],
    ['phone-portrait-light', 390, 844, 'light'],
    ['phone-portrait-dark', 390, 844, 'dark'],
    ['phone-landscape-light', 844, 390, 'light'],
    ['phone-landscape-dark', 844, 390, 'dark'],
    ['tablet-light', 768, 1024, 'light'],
    ['tablet-dark', 768, 1024, 'dark'],
    ['desktop-light', 1280, 800, 'light'],
    ['desktop-dark', 1280, 800, 'dark'],
  ];

  for (const [name, w, h, scheme] of viewports) {
    await setViewport(cdp, w, h, scheme);
    const bytes = await shot(cdp, `${name}.png`);
    const dom = await auditDom(cdp);
    report.captures[name] = { file: `${name}.png`, bytes, dom };
    assert.equal(dom.viewport.hOverflow, false, `${name}: horizontal overflow detected`);
    assert.equal(dom.unnamedVisibleButtons, 0, `${name}: unnamed visible button found`);
    assert.equal(dom.selectsCount, 0, `${name}: expected compact popover instead of raw select stack`);
    assert.equal(dom.firstRow?.visibleInViewport, true, `${name}: first row must be visible`);
    assert.equal(dom.add?.bg, 'rgb(0, 117, 255)', `${name}: Add button must be primary blue`);
    assert.ok(dom.scopeGroup && dom.scopeGroup.w >= 115 && dom.scopeGroup.w <= 185, `${name}: All/Pinned radiogroup must be compact (115..185px), got ${JSON.stringify(dom.scopeGroup)}`);
    if (w >= 700) {
      assert.equal(dom.addLeftOfSettings, true, `${name}: Add must be left of Settings`);
      assert.equal(dom.sidebarTop, 0, `${name}: sidebar must reach top y=0, got ${dom.sidebarTop}`);
      assert.equal(dom.sidebarHeight, h, `${name}: sidebar must span full viewport height ${h}, got ${dom.sidebarHeight}`);
    } else {
      assert.equal(dom.hasBottomBar, true, `${name}: portrait must show bottom navigation bar`);
      assert.equal(dom.settings, null, `${name}: portrait must not duplicate Settings gear in header`);
    }
    if (w === 320) {
    const titleFit = await cdp.eval(`(() => {
      const el = document.querySelector('[data-testid="wwn.machines.row.apple-container"] [data-testid="wwn.machines.match-name"]');
      return el ? { text: el.textContent.trim(), scrollW: el.scrollWidth, clientW: el.clientWidth } : null;
    })()`);
    assert.ok(titleFit && titleFit.scrollW <= titleFit.clientW + 1, `320px Apple Container title must not truncate: ${JSON.stringify(titleFit)}`);
    record('320px:title-untruncated', true, titleFit);
  }
  record(`viewport:${name}`, true, { addH: dom.add?.rect?.h, scopeH: dom.scopeAll?.rect?.h, sidebarTop: dom.sidebarTop, hasBottomBar: dom.hasBottomBar, addContrast: dom.add?.contrast });
  }

  // Interactive flows on desktop light
  await setViewport(cdp, 1280, 800, 'light');

  // 1. Search quality: Lab -> ONLY lab; nonsense -> 0 rows; clear -> 4 rows
  const searchLab = await clearAndTypeSearch(cdp, 'Lab');
  report.interactions.searchLab = searchLab;
  await shot(cdp, 'desktop-search-lab.png');
  assert.deepEqual(searchLab.rows, ['wwn.machines.row.lab'], `expected only Lab box, got ${JSON.stringify(searchLab.rows)}`);
  record('search:Lab-only', true, searchLab);

  const searchNone = await clearAndTypeSearch(cdp, 'zzzznotfound');
  report.interactions.searchEmpty = searchNone;
  await shot(cdp, 'desktop-search-empty.png');
  assert.deepEqual(searchNone.rows, [], `expected 0 rows for nonsense query, got ${JSON.stringify(searchNone.rows)}`);
  assert.equal(searchNone.hasEmpty, true, 'expected empty state message for nonsense query');
  record('search:empty-state', true, searchNone);

  const searchCleared = await clearAndTypeSearch(cdp, '');
  report.interactions.searchCleared = searchCleared;
  assert.equal(searchCleared.rows.length, 4, `expected 4 rows after clear, got ${searchCleared.rows.length}`);
  record('search:cleared', true, searchCleared);

  // 2. Scope Pinned -> All
  await cdp.mustClick('[data-testid="scope-pinned"]');
  const pinnedState = await cdp.eval(`({
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
    checked: document.querySelector('[data-testid="scope-pinned"]')?.getAttribute('aria-checked'),
  })`);
  report.interactions.scopePinned = pinnedState;
  assert.deepEqual(pinnedState.rows, ['wwn.machines.row.apple-container', 'wwn.machines.row.desk']);
  assert.equal(pinnedState.checked, 'true');
  record('scope:pinned', true, pinnedState);
  await cdp.mustClick('[data-testid="scope-all"]');

  // 3. Popover filter/sort menu: grouped separators, open, Escape dismiss, landscape scroll
  await cdp.mustClick('[data-testid="machine-options"]');
  const menuState = await cdp.eval(`({
    open: !!document.querySelector('#catalog-options:popover-open'),
    items: [...document.querySelectorAll('#catalog-options button[role="menuitemradio"]')].map(b => b.textContent.trim()),
    separators: document.querySelectorAll('#catalog-options hr').length,
  })`);
  report.interactions.filterMenuOpen = menuState;
  await shot(cdp, 'desktop-filter-menu.png');
  assert.equal(menuState.open, true, 'filter popover must open');
  assert.equal(menuState.items.length, 10, `expected 10 menuitemradio items, got ${menuState.items.length}`);
  record('menu:open-grouped', true, menuState);

  // Escape dismiss
  await pressKey(cdp, 'Escape', 'Escape', 27);
  await wait(200);
  const menuClosed = await cdp.eval(`!document.querySelector('#catalog-options:popover-open')`);
  assert.equal(menuClosed, true, 'Escape must dismiss filter popover');
  record('menu:escape-dismiss', true, { closed: menuClosed });

  // Narrow landscape popover scroll check
  await setViewport(cdp, 844, 390, 'light');
  await cdp.mustClick('[data-testid="machine-options"]');
  const landscapeMenu = await cdp.eval(`(() => {
    const m = document.querySelector('#catalog-options');
    const r = m.getBoundingClientRect();
    return { open: m.matches(':popover-open'), bottom: Math.round(r.bottom), vh: window.innerHeight, scrollH: m.scrollHeight, clientH: m.clientHeight };
  })()`);
  report.interactions.landscapeFilterMenu = landscapeMenu;
  await shot(cdp, 'phone-landscape-filter-menu.png');
  assert.equal(landscapeMenu.open, true);
  assert.ok(landscapeMenu.bottom <= landscapeMenu.vh + 2, `landscape menu clipped: bottom=${landscapeMenu.bottom} vh=${landscapeMenu.vh}`);
  await pressKey(cdp, 'Escape', 'Escape', 27);
  await wait(150);
  record('menu:landscape-fits', true, landscapeMenu);

  // 4. Add -> Cancel & Edit -> Cancel
  await setViewport(cdp, 1280, 800, 'light');
  await cdp.mustClick('[data-testid="machine-add"]');
  const addUrl = await cdp.eval(`location.href`);
  await shot(cdp, 'desktop-add-light.png');
  assert.ok(addUrl.endsWith('/add'), `expected /add, got ${addUrl}`);
  await cdp.mustClick('[data-testid="add-cancel"], [data-testid="edit-cancel"]');
  record('flow:add-cancel', true, { addUrl });

  await cdp.mustClick('[data-testid="inspector-edit"]');
  const editUrl = await cdp.eval(`location.href`);
  assert.ok(editUrl.includes('/m/'), `expected /m/:id, got ${editUrl}`);
  await cdp.mustClick('[data-testid="edit-cancel"], [data-testid="add-cancel"]');
  record('flow:edit-cancel', true, { editUrl });

  // 5. Wide Settings full-height sidebar + active selection, then Phone Settings persistent tabs + sections
  await cdp.mustClick('[data-testid="toolbar-settings"]');
  await wait(350);
  const wideSettingsGeom = await cdp.eval(`(() => {
    const sb = document.querySelector('[data-testid="wawona-settings-sidebar"]');
    const active = document.querySelector('[data-testid="settings-section-display"]');
    return {
      url: location.href,
      sidebarTop: sb ? Math.round(sb.getBoundingClientRect().top) : null,
      sidebarHeight: sb ? Math.round(sb.getBoundingClientRect().height) : null,
      vh: window.innerHeight,
      displaySelected: active?.getAttribute('aria-selected') || null,
    };
  })()`);
  assert.equal(wideSettingsGeom.sidebarTop, 0, `desktop settings sidebar must start at y=0, got ${JSON.stringify(wideSettingsGeom)}`);
  assert.equal(wideSettingsGeom.sidebarHeight, 800, `desktop settings sidebar must span 800px, got ${JSON.stringify(wideSettingsGeom)}`);
  assert.equal(wideSettingsGeom.displaySelected, 'true', `display section must be selected on desktop settings`);
  await shot(cdp, 'desktop-settings-light.png');
  record('settings:wide-full-height-sidebar', true, wideSettingsGeom);

  // True wide Settings search filter: Bridge -> 1 row, nonsense -> 0 + empty state, clear -> 10 rows
  const typeDesktopSettings = async (text) => {
    await cdp.eval(`(() => { const s = document.querySelector('[data-testid="settings-search"]'); if (!s) throw new Error('desktop settings-search missing'); s.focus(); s.select(); })()`);
    await pressKey(cdp, 'Backspace', 'Backspace', 8);
    if (text) await cdp.send('Input.insertText', { text });
    await wait(250);
    return await cdp.eval(`({
      rows: [...document.querySelectorAll('[data-testid^="settings-section-"]')].filter(el => el.dataset.testid !== 'settings-section-back' && el.dataset.testid !== 'settings-section-close' && el.offsetParent !== null).map(el => el.dataset.testid),
      hasEmpty: !!document.querySelector('[data-testid="settings-empty-search"]'),
    })`);
  };
  const wideBridge = await typeDesktopSettings('Bridge');
  assert.deepEqual(wideBridge.rows, ['settings-section-bridge'], `wide settings "Bridge" must show only bridge, got ${JSON.stringify(wideBridge.rows)}`);
  await shot(cdp, 'desktop-settings-search-bridge.png');
  const wideEmpty = await typeDesktopSettings('zzzznotfound');
  assert.deepEqual(wideEmpty.rows, [], `wide settings nonsense must show 0 rows, got ${JSON.stringify(wideEmpty.rows)}`);
  assert.equal(wideEmpty.hasEmpty, true, 'wide settings empty search state missing');
  const wideClear = await typeDesktopSettings('');
  assert.equal(wideClear.rows.length, 10, `wide settings clear must restore 10 rows, got ${wideClear.rows.length}`);
  record('settings:wide-search-filter', true, { wideBridge, wideEmpty, restoredCount: wideClear.rows.length });

  await setViewport(cdp, 390, 844, 'light');
  await wait(250);
  const phoneSettingsGeom = await cdp.eval(`(() => {
    const hdr = document.querySelector('[data-testid="wawona-settings-header"]');
    const r = hdr ? { x: Math.round(hdr.getBoundingClientRect().x), w: Math.round(hdr.getBoundingClientRect().width) } : null;
    const settingsTab = document.querySelector('[data-testid="bottom-tab-settings"]');
    return {
      url: location.href,
      header: r,
      vw: window.innerWidth,
      hasBottomBar: !!document.querySelector('[data-testid="wawona-bottom-bar"]'),
      settingsTabSelected: settingsTab?.getAttribute('aria-selected') || null,
      hasDoneBtn: !!document.querySelector('[data-testid="settings-close"]'),
    };
  })()`);
  assert.equal(phoneSettingsGeom.header?.w, 390, `phone settings header must span 390px, got ${JSON.stringify(phoneSettingsGeom)}`);
  assert.equal(phoneSettingsGeom.hasBottomBar, true, 'phone settings root must persist bottom navigation bar');
  assert.equal(phoneSettingsGeom.settingsTabSelected, 'true', 'Settings tab must be selected on Settings root');
  assert.equal(phoneSettingsGeom.hasDoneBtn, false, 'phone settings root must not show redundant Done button');
  await shot(cdp, 'phone-settings-light.png');
  await setViewport(cdp, 390, 844, 'dark');
  await shot(cdp, 'phone-settings-dark.png');
  await setViewport(cdp, 390, 844, 'light');
  record('settings:phone-persistent-tabs', true, phoneSettingsGeom);

  for (const [id, heading] of [
    ['display', 'Display'],
    ['input', 'Input'],
    ['bridge', 'Bridge'],
    ['tags', 'Tags'],
  ]) {
    await cdp.mustClick(`[data-testid="settings-section-${id}"]`);
    await wait(350);
    const sec = await cdp.eval(`({
      url: location.href,
      hasContainer: !!document.querySelector('[data-testid="wawona-settings-${id}"]'),
      heading: document.querySelector('[data-testid="wawona-settings-section-header"] h1')?.textContent?.trim() || null,
    })`);
    assert.ok(sec.url.endsWith(`/settings/${id}`), `expected /settings/${id}, got ${sec.url}`);
    assert.equal(sec.hasContainer, true, `expected wawona-settings-${id} container`);
    assert.equal(sec.heading, heading, `expected heading ${heading}, got ${sec.heading}`);
    if (id === 'display') await shot(cdp, 'phone-settings-display.png');
    await cdp.mustClick('[data-testid="settings-section-back"]');
    await wait(250);
    const backUrl = await cdp.eval(`location.href`);
    assert.ok(backUrl.endsWith('/settings'), `expected back to /settings, got ${backUrl}`);
    record(`settings:section-${id}`, true, sec);
  }

  // Verify Settings root search ACTUALLY filters rows, opens filtered section, shows empty state, and restores
  await cdp.mustClick('[data-testid="bottom-search-open"]');
  await wait(200);
  const typeSettings = async (text) => {
    await cdp.eval(`(() => { const s = document.querySelector('[data-testid="settings-search"]'); if (!s) throw new Error('settings-search missing'); s.focus(); s.select(); })()`);
    await pressKey(cdp, 'Backspace', 'Backspace', 8);
    if (text) await cdp.send('Input.insertText', { text });
    await wait(300);
    return await cdp.eval(`({
      value: document.querySelector('[data-testid="settings-search"]')?.value ?? null,
      rows: [...document.querySelectorAll('[data-testid^="settings-section-"]')].filter(el => el.dataset.testid !== 'settings-section-back' && el.dataset.testid !== 'settings-section-close' && el.offsetParent !== null).map(el => el.dataset.testid),
      hasEmpty: !!document.querySelector('[data-testid="settings-empty-search"]'),
    })`);
  };
  const bridgeFilter = await typeSettings('Bridge');
  await shot(cdp, 'phone-settings-search-open.png');
  assert.deepEqual(bridgeFilter.rows, ['settings-section-bridge'], `settings search "Bridge" must show only bridge row, got ${JSON.stringify(bridgeFilter.rows)}`);

  await cdp.mustClick('[data-testid="settings-section-bridge"]');
  await wait(300);
  const bridgeUrl = await cdp.eval(`location.href`);
  const bridgeHeading = await cdp.eval(`document.querySelector('[data-testid="wawona-settings-section-header"] h1')?.textContent?.trim() || null`);
  assert.ok(bridgeUrl.endsWith('/settings/bridge'), `expected /settings/bridge, got ${bridgeUrl}`);
  assert.equal(bridgeHeading, 'Bridge', `expected heading Bridge, got ${bridgeHeading}`);
  await cdp.mustClick('[data-testid="settings-section-back"]');
  await wait(250);

  const emptySettings = await typeSettings('zzzznotfound');
  assert.deepEqual(emptySettings.rows, [], `settings search "zzzznotfound" must show 0 rows, got ${JSON.stringify(emptySettings.rows)}`);
  assert.equal(emptySettings.hasEmpty, true, 'settings empty search state missing');

  await cdp.mustClick('[data-testid="bottom-search-close"]');
  await wait(250);
  const settingsRestored = await cdp.eval(`({
    tab: document.querySelector('[data-testid="bottom-tab-settings"]')?.getAttribute('aria-selected'),
    count: [...document.querySelectorAll('[data-testid^="settings-section-"]')].filter(el => el.dataset.testid !== 'settings-section-back' && el.dataset.testid !== 'settings-section-close' && el.offsetParent !== null).length,
  })`);
  assert.equal(settingsRestored.tab, 'true', 'closing settings search must restore Settings tab');
  assert.equal(settingsRestored.count, 10, `closing settings search must restore 10 rows, got ${settingsRestored.count}`);
  record('settings:phone-search-and-restore', true, { bridgeFilter, emptySettings, settingsRestored });

  await cdp.mustClick('[data-testid="bottom-tab-machines"]');
  await wait(350);
  const machinesUrl = await cdp.eval(`location.href`);
  assert.ok(!machinesUrl.includes('/settings'), `expected root machines route, got ${machinesUrl}`);

  // Verify browser history back/forward actually navigates between /settings and /
  await cdp.eval(`history.back()`);
  await wait(350);
  const histBack = await cdp.eval(`location.href`);
  assert.ok(histBack.endsWith('/settings'), `history.back() must return to /settings, got ${histBack}`);
  await cdp.eval(`history.forward()`);
  await wait(350);
  const histFwd = await cdp.eval(`location.href`);
  assert.ok(!histFwd.includes('/settings'), `history.forward() must return to /, got ${histFwd}`);
  record('history:back-forward', true, { machinesUrl, histBack, histFwd });

  // 6. Portrait expandable bottom Search flow
  await setViewport(cdp, 390, 844, 'light');
  await wait(250);
  await cdp.mustClick('[data-testid="bottom-search-open"]');
  await wait(250);
  const portraitSearchLab = await clearAndTypeSearch(cdp, 'Lab');
  report.interactions.portraitSearchLab = portraitSearchLab;
  await shot(cdp, 'phone-portrait-search-open.png');
  assert.deepEqual(portraitSearchLab.rows, ['wwn.machines.row.lab'], `portrait search Lab expected only lab, got ${JSON.stringify(portraitSearchLab.rows)}`);
  await cdp.mustClick('[data-testid="bottom-search-close"]');
  await wait(250);
  const portraitAfterClose = await cdp.eval(`({
    hasBottomTabs: !!document.querySelector('[data-testid="bottom-tab-machines"]'),
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
  })`);
  assert.equal(portraitAfterClose.hasBottomTabs, true, 'closing search must restore bottom tabs');
  assert.equal(portraitAfterClose.rows.length, 4, 'closing search must restore all 4 rows');
  record('portrait:expandable-search', true, { portraitSearchLab, portraitAfterClose });

  // 7. Keyboard focus check
  await setViewport(cdp, 1280, 800, 'light');
  await pressKey(cdp, 'Tab', 'Tab', 9);
  await pressKey(cdp, 'Tab', 'Tab', 9);
  report.interactions.keyboardFocus = await auditDom(cdp);
  await shot(cdp, 'desktop-focus-light.png');

  report.consoleErrors = cdp.consoleErrors;
  report.pageErrors = cdp.pageErrors;
  assert.equal(cdp.consoleErrors.length, 0, `console errors: ${cdp.consoleErrors.join('; ')}`);
  assert.equal(cdp.pageErrors.length, 0, `page errors: ${cdp.pageErrors.join('; ')}`);

  await writeFile(join(outDir, 'report.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({ ok: true, passedChecks: checks.length, consoleErrors: 0, pageErrors: 0, checks: checks.map((c) => c.name) }));
} finally {
  try { ws?.close(); } catch {}
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
