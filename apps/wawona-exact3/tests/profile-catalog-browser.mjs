// Actual browser IndexedDB proof for the candidate module (not product UI).
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { readFile, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const { chromium, firefox, webkit } = require("playwright");
const here = dirname(fileURLToPath(import.meta.url));
const moduleRoot = resolve(here, "../modules/wawona-profile-store/web");
const resultPath = process.argv[2] ?? "profile-catalog-browser.json";
const files = {
  "/module/index.mjs": "index.mjs",
  "/module/catalog-store.mjs": "catalog-store.mjs",
};
const server = createServer(async (req, res) => {
  try {
    if (req.url === "/") {
      res.writeHead(200, { "Content-Type": "text/html" }).end("<!doctype html><title>Catalog storage proof</title>");
    } else if (Object.hasOwn(files, req.url)) {
      res.writeHead(200, { "Content-Type": "text/javascript" }).end(await readFile(join(moduleRoot, files[req.url])));
    } else res.writeHead(404).end();
  } catch { res.writeHead(500).end(); }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const origin = `http://127.0.0.1:${server.address().port}`;

const overrideKeys = [
  "decorationOverrides", "launchOverrides", "socketOverrides", "hostOverrides",
  "portOverrides", "userOverrides", "profileTouch", "profileEmulation",
  "profileGraphics", "profileScale",
];
const payload = (name) => ({
  catalogJson: JSON.stringify({ profiles: [{ id: "test", name }], tags: [], links: [], nextTag: 0 }),
  overrides: Object.fromEntries(overrideKeys.map((key) => [key, [name]])),
});
async function load(page) {
  return page.evaluate(async () => JSON.parse(await (await import("/module/index.mjs")).loadCatalog()));
}
async function commit(page, expected, value) {
  return page.evaluate(async ({ expectedRevision, value }) => JSON.parse(await (await import("/module/index.mjs")).commitCatalog({
    expectedRevision, payload: JSON.stringify(value),
  })), { expectedRevision: String(expected), value });
}
async function launch(browser, profile) {
  const context = await browser.launchPersistentContext(profile, { headless: true });
  const page = context.pages()[0] ?? await context.newPage();
  await page.goto(origin);
  return { context, page };
}

const receipts = [];
try {
  for (const [engine, browser] of Object.entries({ chromium, firefox, webkit })) {
    const profile = await mkdtemp(join(tmpdir(), `wawona-catalog-${engine}-`));
    let context;
    try {
      let page;
      ({ context, page } = await launch(browser, profile));
      assert.deepEqual(await load(page), { status: "missing", revision: 0 });
      const old = await commit(page, 0, payload("old"));
      assert.equal(old.status, "committed");
      assert.equal(old.snapshot.revision, 1);
      const userAgent = await page.evaluate(() => navigator.userAgent);
      await page.reload();
      assert.deepEqual(await load(page), { status: "loaded", snapshot: old.snapshot });
      await context.close();
      ({ context, page } = await launch(browser, profile));
      assert.deepEqual(await load(page), { status: "loaded", snapshot: old.snapshot });
      // Abort a real readwrite transaction after the real put succeeded.
      const aborted = await page.evaluate(async (value) => (await import("/module/catalog-store.mjs")).commitPayload(1, value, { abortAfterWrite: true }), payload("aborted"));
      assert.equal(aborted.status, "not_committed");
      assert.equal(aborted.code, "transaction_aborted");
      await page.reload();
      assert.deepEqual(await load(page), { status: "loaded", snapshot: old.snapshot });
      const second = await context.newPage();
      await second.goto(origin);
      const [a, b] = await Promise.all([
        commit(page, 1, payload("first")),
        commit(second, 1, payload("second")),
      ]);
      const winners = [a, b].filter((r) => r.status === "committed");
      const conflicts = [a, b].filter((r) => r.status === "conflict");
      assert.equal(winners.length, 1);
      assert.equal(conflicts.length, 1);
      assert.equal(conflicts[0].actual, 2);
      assert.equal(winners[0].snapshot.revision, 2);
      assert.equal(Object.keys(winners[0].snapshot.payload.overrides).length, 10);
      await context.close();
      ({ context, page } = await launch(browser, profile));
      assert.deepEqual(await load(page), { status: "loaded", snapshot: winners[0].snapshot });
      const incomplete = payload("invalid");
      delete incomplete.overrides.profileTouch;
      assert.equal((await commit(page, 2, incomplete)).status, "not_committed");
      assert.deepEqual(await load(page), { status: "loaded", snapshot: winners[0].snapshot });
      // Real corruption in this disposable test profile cannot silently seed
      // or overwrite the prior store. Never run against the user's profile.
      await page.evaluate(() => new Promise((resolve, reject) => {
        const request = indexedDB.open("com.aspauldingcode.wawona.exact.profile-catalog.v1", 1);
        request.onerror = () => reject(request.error);
        request.onsuccess = () => {
          const db = request.result;
          const tx = db.transaction("catalog", "readwrite");
          tx.oncomplete = () => { db.close(); resolve(); };
          tx.onabort = () => { db.close(); reject(tx.error); };
          tx.objectStore("catalog").put({ format: 1, revision: 2, payload: {} }, "current");
        };
      }));
      assert.equal((await load(page)).status, "corrupt");
      assert.equal((await commit(page, 2, payload("replacement"))).status, "corrupt");
      assert.equal((await load(page)).status, "corrupt");
      const receipt = {
        engine, userAgent, durability: old.durability,
        reload: true, reopenedPersistentBrowser: true, actualAbortedTransaction: true,
        staleConflict: true, completeTenOverrides: true, corruptionRefusal: true,
        proof: "real browser native IndexedDB, direct candidate module; no product UI wiring",
      };
      receipts.push(receipt);
      await writeFile(resultPath, JSON.stringify(receipts, null, 2) + "\n");
      console.log(JSON.stringify(receipt));
    } finally {
      await context?.close().catch(() => {});
      await rm(profile, { recursive: true, force: true });
    }
  }
} finally {
  await new Promise((resolve) => server.close(resolve));
}
assert.equal(receipts.length, 3);
