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
const failures = [];
async function snapshot(page, name) {
  const file = `${engine}-product-${name}.png`;
  const bytes = await page.screenshot({path: join(output, file)});
  receipts.push({file, sha256: createHash('sha256').update(bytes).digest('hex'), bytes: bytes.length});
}
async function visible(locator) { await locator.waitFor({state:'visible', timeout:15000}); }
const rowPrefix = 'wwn.machines.row.';
async function waitForRows(page, ids, ordered = true) {
  await page.waitForFunction(({prefix, expected, ordered}) => {
    const actual = Array.from(document.querySelectorAll('[data-testid^="' + prefix + '"]'))
      .filter(e => e.getClientRects().length && getComputedStyle(e).visibility !== 'hidden')
      .map(e => e.dataset.testid.slice(prefix.length));
    return JSON.stringify(ordered ? actual : actual.sort()) === JSON.stringify(expected);
  }, {prefix: rowPrefix, expected: ordered ? ids : [...ids].sort(), ordered}, {timeout:15000});
}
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
    try {
      const response = await page.goto(origin);
      assert.equal(response.status(), 200);
      await visible(page.getByTestId('wawona-root'));
      const row = page.getByTestId('wwn.machines.row.apple-container');
      await visible(row);
      assert.equal(await row.evaluate(e => e.tagName), 'BUTTON');
      const search = page.getByRole('searchbox', {name:'Search machines'});
      await visible(search);
      await snapshot(page, name+'-initial');
      await waitForRows(page, ['apple-container','desk','laptop','lab'], false);
      // Fuzzy search spans all profile fields, not just names. The exact name
      // ranks first, but other subsequence matches are valid.
      await search.pressSequentially('Lab box');
      assert.equal(await search.inputValue(), 'Lab box');
      await waitForRows(page, ['lab','desk','apple-container']);
      await snapshot(page, name+'-fuzzy-search');
      // A term unique to Lab's subtitle must truly filter all other rows.
      await search.fill('advanced');
      await waitForRows(page, ['lab']);
      await row.waitFor({state:'hidden'});
      await search.fill('QZXVQZXV');
      await waitForRows(page, []);
      await visible(page.getByText('No matching machines', {exact:true}));
      await snapshot(page, name+'-empty-search');
      await search.fill('');
      await waitForRows(page, ['apple-container','desk','laptop','lab'], false);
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
      assert.equal((await page.getByTestId('inspector-start').innerText()).trim(), 'Open viewer');
      if (!mobile) {
        await visible(page.getByText('An authenticated WebSocket bridge is required', {exact:true}));
        await visible(page.getByText('In-app session tab', {exact:true}));
        await visible(page.getByText('Not available in browser viewer', {exact:true}));
        assert.equal(await page.getByText('Guest must connect to this Mac', {exact:true}).count(), 0);
      }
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
    } catch (error) {
      // Preserve exact failure state rather than hiding the failed gate behind
      // a timeout. Test profiles are synthetic seeds; never enter a real token.
      await snapshot(page, name+'-failure').catch(() => {});
      await writeFile(join(output, `${engine}-product-${name}-failure.json`), JSON.stringify({
        url: page.url(), error: String(error), pageErrors: errors,
        html: await page.content().catch(() => ''),
      }, null,2)+'\n');
      failures.push({device:name, error:String(error)});
    } finally {
      await context.close();
    }
  }
  if (!failures.length) console.log(`${engine}: product Contract launch, search, selection, session and Settings smoke passed`);
  await writeFile(join(output,`${engine}-product-receipt.json`),JSON.stringify({
    engine, version:browser.version(), scope:'actual published Wawona Contract, native browser DOM',
    screenshots:receipts, failures, actual_wayland_client:false, authenticated_wayland_seat:false,
  },null,2)+'\n');
  assert.deepEqual(failures, [], 'one or more device profiles failed');
} finally {
  await browser.close();
}
