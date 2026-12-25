// Browser launch and navigation smoke for the built Wawona Product Contract.
// Never substitutes the presentation-module fixture for the product.
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
const require = createRequire(import.meta.url);
const playwright = require('playwright');
const [origin, output, engine = 'chromium'] = process.argv.slice(2);
assert.ok(origin && output && ['chromium','firefox','webkit'].includes(engine));
await mkdir(output, {recursive: true});
const browser = await playwright[engine].launch(process.env.CHROMIUM_PATH && engine === 'chromium'
  ? {executablePath: process.env.CHROMIUM_PATH, args: ['--no-sandbox', '--disable-dev-shm-usage']}
  : {});
const receipts = [];
async function snapshot(page, name) {
  const file = `${engine}-product-${name}.png`;
  const bytes = await page.screenshot({path: join(output, file)});
  receipts.push({file, sha256: createHash('sha256').update(bytes).digest('hex'), bytes: bytes.length});
}
async function visible(locator) { await locator.waitFor({state:'visible', timeout:15000}); }
try {
  for (const mobile of [false, true]) {
    const name = mobile ? 'phone' : 'desktop';
    const context = await browser.newContext({
      viewport: mobile ? {width:390,height:844} : {width:1100,height:760},
      hasTouch: mobile,
    });
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    const response = await page.goto(origin);
    assert.equal(response.status(), 200);
    await visible(page.getByTestId('wawona-root'));
    const row = page.getByTestId('wwn.machines.row.apple-container');
    await visible(row);
    assert.equal(await row.evaluate(e => e.tagName), 'BUTTON');
    const search = page.getByRole('searchbox', {name:'Search machines'});
    await visible(search);
    await search.fill('Lab box');
    await visible(page.getByTestId('wwn.machines.row.lab'));
    await row.waitFor({state:'hidden'});
    await search.fill('');
    await visible(row);
    await snapshot(page, name+'-machines');
    if (!mobile) {
      await visible(page.getByTestId('wawona-machines-sidebar'));
      await visible(page.getByTestId('wawona-machine-inspector'));
      const side = await page.getByTestId('wawona-machines-sidebar').boundingBox();
      const detail = await page.getByTestId('wawona-machine-inspector').boundingBox();
      assert.ok(side.x + side.width <= detail.x + 2, 'desktop split overlaps');
      await row.press('Enter');
    } else {
      await row.tap();
    }
    await visible(page.getByTestId('inspector-start'));
    await snapshot(page, name+'-detail');
    const start = page.getByTestId('inspector-start');
    if (mobile) await start.tap(); else await start.press('Enter');
    await visible(page.getByLabel('Bridge WebSocket URL'));
    await visible(page.getByLabel('Session token'));
    await visible(page.getByRole('img', {name:'Read-only Wayland frame stream'}));
    await snapshot(page, name+'-presentation');
    assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), true);
    // A direct page load must also enter the genuine Settings Contract.
    const settings = await page.goto(new URL('/settings', origin).href);
    assert.equal(settings.status(), 200);
    await visible(page.getByTestId('settings-section-display'));
    await page.getByTestId('settings-section-display').click();
    await visible(page.getByTestId('wawona-settings-section-header'));
    await snapshot(page, name+'-display-settings');
    assert.deepEqual(errors, []);
    await context.close();
  }
  console.log(`${engine}: product Contract launch, search, selection, session and Settings smoke passed`);
  await writeFile(join(output,`${engine}-product-receipt.json`),JSON.stringify({
    engine, version:browser.version(), scope:'actual published Wawona Contract, native browser DOM',
    screenshots:receipts, actual_wayland_client:false, authenticated_wayland_seat:false,
  },null,2)+'\n');
} finally {
  await browser.close();
}
