// Browser platform storage adapter; no UI or compositor transport logic.
import { loadSnapshot, commitPayload, parseRevision } from "./catalog-store.mjs";

export async function loadCatalog() {
  return JSON.stringify(await loadSnapshot());
}

export async function commitCatalog({ expectedRevision, payload }) {
  let value;
  try {
    value = JSON.parse(payload);
  } catch {
    return JSON.stringify({ status: "not_committed", code: "invalid_payload" });
  }
  return JSON.stringify(await commitPayload(parseRevision(expectedRevision), value));
}
