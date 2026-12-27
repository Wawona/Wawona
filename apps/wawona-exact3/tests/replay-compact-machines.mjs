// Verify the same product change on the separately pinned Web branch without editing that branch.
import assert from 'node:assert/strict';
import {readFile,writeFile} from 'node:fs/promises';

const [sharedBeforePath,sharedAfterPath,webPath] = process.argv.slice(2);
const before=await readFile(sharedBeforePath,'utf8');
const after=await readFile(sharedAfterPath,'utf8');
let web=await readFile(webPath,'utf8');
function compact(s) {
  const start=s.indexOf('                          elif browsingMachines:');
  assert.ok(start>=0);
  const end=s.indexOf('                          else:',start);
  assert.ok(end>start);
  return {start,end,text:s.slice(start,end)};
}
function actions(s) {
  const xs=compact(s).text.split('\n');
  const a=xs.findIndex(x=>x.includes('testId="machine-add"'));
  const b=xs.findIndex(x=>x.includes('testId="toolbar-settings"'));
  assert.ok(a>=0&&b>=0&&Math.abs(a-b)===2&&xs[a+1].includes('symbol:add')&&xs[b+1].includes('symbol:settings'));
  return {xs,a,b};
}
const original=actions(before), final=actions(after), replay=actions(web);
assert.ok(original.b<original.a&&final.a<final.b&&replay.b<replay.a);
const header=compact(web);
const swapped=replay.xs.slice();
swapped.splice(replay.b,4,replay.xs[replay.a],replay.xs[replay.a+1],replay.xs[replay.b],replay.xs[replay.b+1]);
web=web.slice(0,header.start)+swapped.join('\n')+web.slice(header.end);
function row(s) {
  const start=s.indexOf('                                        button press=selectMachine(m.id) testId=');
  const end=s.indexOf('\n                      for enc in clientTabEncs key=enc:',start);
  assert.ok(start>=0&&end>start);
  return {start,end,text:s.slice(start,end)};
}
const sharedOld=row(before).text, sharedNew=row(after).text, webOld=row(web);
assert.equal(sharedOld,webOld.text,'only replay if compact row source is identical');
assert.ok(sharedOld.includes('min-height=56')&&!sharedNew.includes('min-height=56'));
web=web.slice(0,webOld.start)+sharedNew+web.slice(webOld.end);
assert.ok(actions(web).a<actions(web).b);
assert.equal((before.match(/wayland-present testId="wwn.compositor.surface"/g)||[]).length,2);
assert.equal((after.match(/wayland-present testId="wwn.compositor.surface"/g)||[]).length,2);
assert.equal((web.match(/wayland-present testId="wwn.compositor.surface"/g)||[]).length,2);
await writeFile(webPath,web);
console.log('Replayed identical compact row source and header action order; retained Web-specific colors, sizes, data, session logic and both compositor surfaces.');
