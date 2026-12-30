import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  machineProfilePut, machineProfileDelete, machineProfilePatch,
  machineProfiles, machineSearchHits, machineTags, sidebarSnapshot,
} from "../app.ts";

const source = readFileSync(new URL("../app.contract", import.meta.url), "utf8");
const empty = source.match(/derive catalogInput = .*?\? (".*") : catalogState/);
assert.ok(empty);
let saved = JSON.parse(empty[1]);
assert.deepEqual(machineProfiles(saved), []);
function save(id: string, name: string, tag: string) {
  saved = machineProfilePut(saved, id, name, "Remote bridge", "REMOTE", "BRIDGE",
    "", "symbol:link", "", false, false, tag, "Blue").name;
}
save("a", "North", "Home");
save("b", "North", "Work");
const work = machineTags(saved).find(t => t.name === "Work");
assert.ok(work);
const rows = (q: string, tag = "") =>
  JSON.parse(sidebarSnapshot(saved, q, tag, "no").payload).machines.map(m => m.id);
assert.deepEqual(rows("nOrTh", work.id), ["b"]);
assert.deepEqual(rows("missing", work.id), []);
assert.deepEqual(rows(""), ["a", "b"]);
saved = machineProfilePatch(saved, "b", "pinned", "true").name;
assert.deepEqual(machineSearchHits(saved, "NORTH").map(h => h.profile.pinned), [false, true]);
saved = machineProfilePatch(saved, "b", "pinned", "false").name;
save("b", "South", "Work");
assert.deepEqual(rows("north"), ["a"]);
assert.equal(machineSearchHits(saved, "south")[0].profile.pinned, false);
saved = machineProfileDelete(saved, "a").name;
assert.deepEqual(rows(""), ["b"]);
for (let i = 0; i < 130; ++i) save("test-" + i, "Station " + i, "Work");
save("last", "Zenith", "Home");
assert.equal(machineProfiles(saved).length, 132);
assert.deepEqual(machineSearchHits(saved, "zEnItH").map(h => h.profile.id), ["last"]);
assert.equal(source.match(/wayland-present testId="wwn.compositor.surface"/g)?.length, 2);
console.log("Catalog data calls passed: empty, CRUD, tag + search, pin/unpin, result 132, two surface sites");

// The view bounds work after the store resolves the query.
const overflow = JSON.parse(saved);
overflow.profiles = Array.from({ length: 2049 }, (_, i) => ({
  ...overflow.profiles[0], id: "remote-" + i,
  name: i === 2048 ? "Quasar" : "Station " + i,
}));
overflow.links = [];
const large = JSON.stringify(overflow);
assert.equal(machineProfiles(large).length, 2049);
assert.deepEqual(machineSearchHits(large, "quasar").map(h => h.profile.id), ["remote-2048"]);
console.log("Whole-catalog search returned remote-2048 from 2049 profiles");
