// Mirror the versioned transport envelope in domain/profile_store/exact_catalog.
// Catalog calculations and user actions stay in the shared app.ts/Contract.
const DATABASE = "com.aspauldingcode.wawona.exact.profile-catalog.v1";
const STORE = "catalog";
const KEY = "current";
const FORMAT = 1;
const MAX_BYTES = 1024 * 1024;
const OVERRIDES = Object.freeze([
  "decorationOverrides", "launchOverrides", "socketOverrides", "hostOverrides",
  "portOverrides", "userOverrides", "profileTouch", "profileEmulation",
  "profileGraphics", "profileScale",
]);

const size = (text) => new TextEncoder().encode(text).length;
const object = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const exactKeys = (value, keys) => object(value) && Object.keys(value).length === keys.length
  && keys.every((key) => Object.hasOwn(value, key));

function validPayload(value) {
  if (!exactKeys(value, ["catalogJson", "overrides"])
      || typeof value.catalogJson !== "string"
      || size(value.catalogJson) > MAX_BYTES
      || !exactKeys(value.overrides, OVERRIDES)) return false;
  let catalog;
  try { catalog = JSON.parse(value.catalogJson); } catch { return false; }
  return object(catalog) && ["profiles", "tags", "links"].every((key) => Array.isArray(catalog[key]))
    && Number.isSafeInteger(catalog.nextTag) && catalog.nextTag >= 0
    && OVERRIDES.every((key) => Array.isArray(value.overrides[key])
      && value.overrides[key].length <= 32
      && value.overrides[key].every((entry) => typeof entry === "string" && size(entry) <= 8192))
    && size(JSON.stringify(value)) <= MAX_BYTES;
}

function validSnapshot(value) {
  return exactKeys(value, ["format", "revision", "payload"])
    && value.format === FORMAT && Number.isSafeInteger(value.revision) && value.revision > 0
    && validPayload(value.payload) && size(JSON.stringify(value)) <= MAX_BYTES;
}

export function parseRevision(value) {
  if (typeof value !== "string" || !/^(0|[1-9]\d*)$/.test(value)) return null;
  const revision = Number(value);
  return Number.isSafeInteger(revision) ? revision : null;
}

function openDatabase() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 1);
    request.onupgradeneeded = () => {
      if (!request.result.objectStoreNames.contains(STORE)) request.result.createObjectStore(STORE);
    };
    let blocked = false;
    request.onerror = () => reject(new Error("catalog_open_failed"));
    request.onblocked = () => {
      blocked = true;
      reject(new Error("catalog_open_blocked"));
    };
    request.onsuccess = () => {
      if (blocked) request.result.close();
      else resolve(request.result);
    };
  });
}

export async function loadSnapshot() {
  let db;
  try {
    db = await openDatabase();
    return await new Promise((resolve) => {
      const tx = db.transaction(STORE, "readonly");
      let outcome = { status: "not_committed", code: "read_failed" };
      tx.oncomplete = () => resolve(outcome);
      tx.onabort = () => resolve({ status: "not_committed", code: "read_aborted" });
      const request = tx.objectStore(STORE).get(KEY);
      request.onsuccess = () => {
        if (request.result === undefined) outcome = { status: "missing", revision: 0 };
        else if (!validSnapshot(request.result)) outcome = { status: "corrupt" };
        else outcome = { status: "loaded", snapshot: request.result };
      };
    });
  } catch {
    return { status: "not_committed", code: "storage_unavailable" };
  } finally {
    db?.close();
  }
}

/**
 * Commit exactly one catalog and its ten override arrays. The optional
 * abortAfterWrite hook is used only by browser regression tests; the public
 * module index never passes it. IDB requests and transactions are real.
 */
export async function commitPayload(expected, payload, { abortAfterWrite = false } = {}) {
  if (!Number.isSafeInteger(expected) || expected < 0 || !validPayload(payload)) {
    return { status: "not_committed", code: "invalid_payload" };
  }
  let db;
  try {
    db = await openDatabase();
    return await new Promise((resolve) => {
      let tx;
      try {
        tx = db.transaction(STORE, "readwrite", { durability: "strict" });
      } catch (error) {
        if (!(error instanceof TypeError)) throw error;
        tx = db.transaction(STORE, "readwrite");
      }
      const durability = tx.durability === "strict" ? "strict" : "browser-default";
      let outcome = { status: "not_committed", code: "write_failed" };
      // A successful put request alone is NOT an acknowledgment.
      tx.oncomplete = () => resolve(outcome);
      tx.onabort = () => resolve({ status: "not_committed", code: "transaction_aborted" });
      const store = tx.objectStore(STORE);
      const read = store.get(KEY);
      read.onsuccess = () => {
        const prior = read.result;
        if (prior !== undefined && !validSnapshot(prior)) {
          outcome = { status: "corrupt" };
          return;
        }
        const actual = prior?.revision ?? 0;
        if (actual !== expected) {
          outcome = { status: "conflict", actual };
          return;
        }
        const revision = actual + 1;
        const snapshot = { format: FORMAT, revision, payload };
        if (!validSnapshot(snapshot)) {
          outcome = { status: "not_committed", code: "snapshot_limit" };
          return;
        }
        const written = store.put(snapshot, KEY);
        written.onsuccess = () => {
          if (abortAfterWrite) {
            tx.abort();
            return;
          }
          outcome = { status: "committed", snapshot, durability };
        };
      };
    });
  } catch {
    return { status: "not_committed", code: "storage_unavailable" };
  } finally {
    db?.close();
  }
}
