"""Run the shipped Contract expressions with Exact's iOS-column engine, without a simulator."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

root = Path(os.environ["EXACT_ROOT"]).resolve()
out = Path(sys.argv[1]).resolve()
out.mkdir(parents=True, exist_ok=True)
product = Path("apps/wawona-exact3/app.contract").read_text()
engine = (root / "engine/core-engine/tests/display_toggle_stacking.rs").read_text()
probe = engine[:engine.index("fn press_label(")] + """
fn main() {
    let src = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let (_, scene) = boot(&src);
    for (_, value) in scene.tables().sides.texts.values() { println!("{}", value); }
}
"""
(out / "probe.rs").write_text(probe)
crates = ["contract", "exact-core-engine", "exact-scene", "exact-engine-api", "exact-core-plan", "exact-core-link", "exact-plan"]
args = ["cargo", "build", "--offline", "--locked", "-j1", "--lib", "--bin", "contract"]
for name in crates:
    args += ["-p", name]
subprocess.run(args, cwd=root, check=True)
lib = root / "target/debug"
flags = ["-Ldependency=" + str(p) for p in (lib / "build").glob("*/*/out")]
flags += ["-Ldependency=" + str(lib / "deps")]
for name in crates:
    module = name.replace("-", "_")
    flags.append(f"--extern={module}={lib}/lib{module}.rlib")
(out / "flags").write_text("\n".join(flags))
subprocess.run(["rustc", "--edition=2021", "@" + str(out / "flags"), str(out / "probe.rs"),
                "-o", str(out / "engine")], cwd=root, check=True)

def line(prefix):
    return next(l for l in product.splitlines() if l.startswith(prefix))

definition = re.search(r"type Machine = \{[^}]+\}", product).group()
helpers = "\n".join(line("fn " + n + "(") for n in ("hasTag", "connectionLabel", "catalogKey", "tabMachineId"))
derived = "\n".join(line("  derive " + n + " = ") for n in (
    "matchedMachines", "openMachineIds", "byIdentity", "byName", "shownMachines", "visiblePins", "unpinned"))
rows = []
for id, name, kind, pin, tag in [
    ("b", "alpha", "REMOTE", True, "Work,Home"), ("z", "Zulu", "PORT", False, "Home"),
    ("a", "ALPHA", "REMOTE", True, "Work"), ("c", "Beta", "REMOTE", False, "Work")
]:
    fields = dict(id=id, name=name, kind=kind, pinned=pin, tag=tag, subtitle="", scope="BRIDGE",
                  summary="", icon="", thumbnail="", running=False)
    rows.append("Machine(" + ", ".join(k+"="+json.dumps(v) for k,v in fields.items()) + ")")
for field, direction, scope, tag, expected in [
    ("name","asc","all","","abcz|ab|cz"),
    ("name","desc","all","","zcab|ab|zc"),
    ("kind","asc","all","","zabc|ab|zc"),
    ("kind","desc","all","","abcz|ab|cz"),
    ("status","asc","all","","zacb|ab|zc"),
    ("status","desc","all","","bacz|ba|cz"),
    ("name","asc","pinned","Home","b|b|"),
    ("name","asc","all","Work","abc|ab|c"),
    ("name","asc","all","Gone","||"),
]:
    source = f'''{definition}
{helpers}
component App:
  derive machines = [{", ".join(rows)}]
  state orderField = "{field}"
  state orderDirection = "{direction}"
  state libraryScope = "{scope}"
  state filterName = "{tag}"
  state clientTabEncs: string[16] = ["b|client|alpha"]
  state sortTags = false
{derived}
  view:
    text (shownMachines.map(m => m.id).join("") + "|" + visiblePins.map(m => m.id).join("") + "|" + unpinned.map(m => m.id).join(""))
'''
    case = out / "order.contract"
    case.write_text(source)
    result = subprocess.check_output([out / "engine", case], text=True).strip()
    assert result == expected, (field,direction,scope,tag,result,expected)
    print(field, direction, scope, tag or "*", result)
    if (field, direction, scope, tag) == ("name", "asc", "all", ""):
        seed = source.replace(line("  derive byIdentity = "), "  derive byIdentity = matchedMachines")
        assert seed != source
        case.write_text(seed)
        wrong = subprocess.check_output([out / "engine", case], text=True).strip()
        assert wrong == "bacz|ba|cz", wrong
        print("control without ID tie-break", wrong)

# Keep the real plan and the same engine fixture. Supply a controlled remote
# through the engine's data call boundary, independently of the app.ts test.
plan = out / "ios.plan"
with (out / "compile.json").open("w") as log:
    subprocess.run([lib / "contract", "build", "apps/wawona/app.contract", "--target", "ios",
                    "--json", "-o", plan], cwd=root, stdout=log, check=True)
driver = engine[:engine.index("fn assert_tables_eq")]
driver = driver.replace("width: 1280.0", "width: 390.0").replace("height: 832.0", "height: 844.0")
driver = driver.replace("    let mut snap = Snapshot::default();",
    '    engine.set_host_platform(Some("ios"));\n    let mut snap = Snapshot::default();')
driver = re.sub(r"let plan = contract::compile\(src\).*?;\n",
    "let plan = exact_plan::Plan::decode(&std::fs::read(src).unwrap()).unwrap();\n", driver)
# A grouped list row exposes a press action without the Button node kind.
driver = driver.replace("it.node.kind == Kind::Button as u32",
    '(it.node.kind == Kind::Button as u32 || (label.starts_with("North,") && has_text(it.node.node)))')
(out / "routes.rs").write_text(driver + Path(__file__).with_name("routes-010.rs").read_text())
subprocess.run(["rustc", "--edition=2021", "@" + str(out / "flags"), str(out / "routes.rs"),
                "-o", str(out / "routes")], cwd=root, check=True)
subprocess.run([out / "routes", plan], check=True)
