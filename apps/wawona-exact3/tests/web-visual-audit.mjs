#!/usr/bin/env bun
// Reusable headless Chromium CDP visual and interaction audit runner for Wawona Exact 3 Web.
// Usage:
//   bun apps/wawona-exact3/tests/web-visual-audit.mjs <pubDir> <outDir> [exactServeMjs] [chromeBin]
// Requires `<pubDir>.json` next to `<pubDir>` from `exact --static-web build ... --json`.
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
}

async function shot(cdp, filename) {
  const { data } = await cdp.send('Page.captureScreenshot', { format: 'png' });
  const buf = Buffer.from(data, 'base64');
  await writeFile(join(outDir, filename), buf);
  return buf.length;
}

async function setViewport(cdp, width, height, scheme = 'light') {
  await cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 2,
    mobile: width < 600,
  });
  await cdp.send('Emulation.setEmulatedMedia', {
    features: [{ name: 'prefers-color-scheme', value: scheme }],
  });
  await wait(250);
}

async function auditDom(cdp) {
  return await cdp.eval(`(() => {
    const q = (s) => document.querySelector(s);
    const rect = (el) => {
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
    };
    const add = q('[data-testid="machine-add"]');
    const settings = q('[data-testid="toolbar-settings"]');
    const search = q('[data-testid="machines-search"]');
    const firstRow = q('[data-testid^="wwn.machines.row."]');
    const allRows = [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')];
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const unnamedVisibleButtons = [...document.querySelectorAll('button')].filter(b => {
      const style = getComputedStyle(b);
      if (style.display === 'none' || style.visibility === 'hidden' || b.offsetParent === null) return false;
      return !(b.getAttribute('aria-label') || b.textContent || b.getAttribute('title') || '').trim();
    }).length;
    return {
      url: location.href,
      title: document.title,
      viewport: { vw, vh, scrollW: document.documentElement.scrollWidth, hOverflow: document.documentElement.scrollWidth > vw + 1 },
      add: add ? { rect: rect(add), bg: getComputedStyle(add).backgroundColor, color: getComputedStyle(add).color, styleAttr: add.getAttribute('data-exact-button-style') } : null,
      settings: settings ? { rect: rect(settings), label: settings.getAttribute('aria-label') } : null,
      addLeftOfSettings: !!(add && settings && add.getBoundingClientRect().left < settings.getBoundingClientRect().left),
      search: search ? { rect: rect(search), value: search.value } : null,
      selectsCount: document.querySelectorAll('select').length,
      hasFilterMenuBtn: !!q('[data-testid="machine-options"]'),
      rowCount: allRows.length,
      rowIds: allRows.map(r => r.dataset.testid),
      firstRow: firstRow ? { id: firstRow.dataset.testid, rect: rect(firstRow), visibleInViewport: firstRow.getBoundingClientRect().top < vh && firstRow.getBoundingClientRect().bottom > 0, bg: getComputedStyle(firstRow).backgroundColor } : null,
      unnamedVisibleButtons,
      browserVersion: navigator.userAgent,
      scheme: matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light',
      activeTag: document.activeElement?.tagName,
      activeTestId: document.activeElement?.dataset?.testid || null,
    };
  })()`);
}

async function typeText(cdp, text) {
  await cdp.send('Input.insertText', { text });
  await wait(250);
}

async function pressKey(cdp, key, code, windowsVirtualKeyCode) {
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode });
  await cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode });
  await wait(120);
}

let ws;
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

  const report = { url, captures: {}, interactions: {}, consoleErrors: [], pageErrors: [] };
  const viewports = [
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
    report.captures[name] = { file: `${name}.png`, bytes, dom: await auditDom(cdp) };
  }

  // Interactive flows on desktop light
  await setViewport(cdp, 1280, 800, 'light');
  await wait(200);

  // 1. Real keyboard typing in search and clear
  await cdp.eval(`(() => { const s = document.querySelector('[data-testid="machines-search"]'); if (s) { s.focus(); s.select(); } })()`);
  await typeText(cdp, 'Lab');
  await wait(350);
  report.interactions.searchTypeLab = await cdp.eval(`({
    value: document.querySelector('[data-testid="machines-search"]')?.value,
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
  })`);
  await shot(cdp, 'desktop-search-lab.png');

  // Clear via Backspace
  for (let i = 0; i < 4; i++) await pressKey(cdp, 'Backspace', 'Backspace', 8);
  await wait(300);
  report.interactions.searchCleared = await cdp.eval(`({
    value: document.querySelector('[data-testid="machines-search"]')?.value,
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
  })`);

  // 2. Scope Pinned -> All
  await cdp.eval(`document.querySelector('[data-testid="scope-pinned"]')?.click()`);
  await wait(250);
  report.interactions.scopePinned = await cdp.eval(`({
    rows: [...document.querySelectorAll('[data-testid^="wwn.machines.row."]')].map(r => r.dataset.testid),
    checked: document.querySelector('[data-testid="scope-pinned"]')?.getAttribute('aria-checked'),
  })`);
  await cdp.eval(`document.querySelector('[data-testid="scope-all"]')?.click()`);
  await wait(250);

  // 3. Compact filter/sort popover menu
  await cdp.eval(`document.querySelector('[data-testid="machine-options"]')?.click()`);
  await wait(250);
  report.interactions.filterMenuOpen = await cdp.eval(`({
    open: !!document.querySelector('#catalog-options:popover-open'),
    items: [...document.querySelectorAll('#catalog-options button[role="menuitemradio"]')].map(b => b.textContent.trim()),
  })`);
  await shot(cdp, 'desktop-filter-menu.png');
  await cdp.eval(`document.querySelector('[data-testid="machine-sort-kind"]')?.click()`);
  await wait(250);
  await cdp.eval(`document.querySelector('[data-testid="machine-options"]')?.click()`);
  await wait(200);
  await cdp.eval(`document.querySelector('[data-testid="machine-sort-name"]')?.click()`);
  await wait(200);

  // 4. Add -> Cancel
  await cdp.eval(`document.querySelector('[data-testid="machine-add"]')?.click()`);
  await wait(450);
  report.interactions.addOpen = {
    url: await cdp.eval(`location.href`),
    hasCancel: await cdp.eval(`!!document.querySelector('[data-testid="add-cancel"], [data-testid="edit-cancel"]')`),
  };
  await shot(cdp, 'desktop-add-light.png');
  await cdp.eval(`(() => { const b = document.querySelector('[data-testid="add-cancel"], [data-testid="edit-cancel"]'); if (b) b.click(); })()`);
  await wait(450);

  // 5. Edit -> Cancel
  await cdp.eval(`document.querySelector('[data-testid="inspector-edit"]')?.click()`);
  await wait(450);
  report.interactions.editOpen = {
    url: await cdp.eval(`location.href`),
  };
  await cdp.eval(`(() => { const b = document.querySelector('[data-testid="edit-cancel"], [data-testid="add-cancel"]'); if (b) b.click(); })()`);
  await wait(450);

  // 6. Settings desktop + phone portrait + section click/back
  await cdp.eval(`document.querySelector('[data-testid="toolbar-settings"]')?.click()`);
  await wait(500);
  await shot(cdp, 'desktop-settings-light.png');
  report.interactions.settingsDesktop = await cdp.eval(`({
    url: location.href,
    hasSidebar: !!document.querySelector('[data-testid="wawona-settings-sidebar"]'),
    hasForm: !!document.querySelector('[data-testid="wawona-settings-form"]'),
  })`);

  await setViewport(cdp, 390, 844, 'light');
  await wait(350);
  report.interactions.settingsPhone = await cdp.eval(`(() => {
    const hdr = document.querySelector('[data-testid="wawona-settings-header"]');
    const list = document.querySelector('[data-testid="wawona-settings"] [data-exact-list]');
    const r = (el) => el ? { x: Math.round(el.getBoundingClientRect().x), w: Math.round(el.getBoundingClientRect().width) } : null;
    return { url: location.href, header: r(hdr), list: r(list), vw: window.innerWidth };
  })()`);
  await shot(cdp, 'phone-settings-light.png');

  await setViewport(cdp, 390, 844, 'dark');
  await wait(300);
  await shot(cdp, 'phone-settings-dark.png');

  // Click Display section on phone and back
  await setViewport(cdp, 390, 844, 'light');
  await wait(250);
  await cdp.eval(`(() => { const b = document.querySelector('[data-testid="settings-nav-display"]'); if (b) b.click(); })()`);
  await wait(350);
  report.interactions.settingsSection = { url: await cdp.eval(`location.href`) };
  await shot(cdp, 'phone-settings-display.png');
  await cdp.eval(`(() => { const b = document.querySelector('[data-testid="settings-section-back"]'); if (b) b.click(); })()`);
  await wait(350);
  report.interactions.settingsBack = { url: await cdp.eval(`location.href`) };

  // 7. Keyboard Tab focus check
  await cdp.eval(`(() => { const b = document.querySelector('[data-testid="settings-close"]'); if (b) b.click(); })()`);
  await wait(450);
  await setViewport(cdp, 1280, 800, 'light');
  await wait(300);
  await pressKey(cdp, 'Tab', 'Tab', 9);
  await pressKey(cdp, 'Tab', 'Tab', 9);
  report.interactions.keyboardFocus = await auditDom(cdp);
  await shot(cdp, 'desktop-focus-light.png');

  report.consoleErrors = cdp.consoleErrors;
  report.pageErrors = cdp.pageErrors;
  await writeFile(join(outDir, 'report.json'), JSON.stringify(report, null, 2));
  console.log(JSON.stringify({
    ok: true,
    consoleErrors: cdp.consoleErrors.length,
    pageErrors: cdp.pageErrors.length,
    captures: Object.keys(report.captures).length,
    searchTypeLab: report.interactions.searchTypeLab,
    searchCleared: report.interactions.searchCleared,
    filterMenuOpen: report.interactions.filterMenuOpen.open,
    settingsPhone: report.interactions.settingsPhone,
  }));
} finally {
  try { ws?.close(); } catch {}
  try { chrome.kill('SIGTERM'); } catch {}
  try { server.kill('SIGTERM'); } catch {}
}
