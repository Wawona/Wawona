#!/usr/bin/env python3
"""Native actual product Settings navigation. No Core or frame-provider claims."""
import hashlib,json,os,signal,subprocess,sys
from pathlib import Path
from PIL import Image
if len(sys.argv)!=5:raise SystemExit("usage: EXACT_NATIVE_DIR PROBE DRIVER CONTRACT")
native,probe,driver,contract=map(lambda p:Path(p).resolve(),sys.argv[1:])
sys.path.insert(0,str(native))
from shape_fixture import native_profile,geometry_mask
profiles=json.loads((native/"watch-profiles.json").read_text())["profiles"]
ids={"square-240","round-240","flat-tire-30-wide-gesture"}
root=Path(os.environ["WWN_SETTINGS_EVIDENCE"]).resolve()
root.mkdir(parents=True,exist_ok=True)
start=["touch:Settings","scroll:bottom","touch:About"]
choose=start+["scroll:bottom","touch:Set log level to debug","scroll:top"]
reopen=choose+["touch:Back to Settings","scroll:bottom","touch:About","scroll:top"]
cases=[
    ("settings","Settings",["touch:Settings"]),
    ("about","About",start),
    ("changed","Log level: debug",choose),
    ("reopened","Log level: debug",reopen),
    ("machines","Machines",reopen+["touch:Back to Settings","touch:Close Settings"]),
]
manifest={"scope":"shared Wawona product with pinned real native desktop Qt toolkit; Settings/About only; no physical watch, Display/Input, or production persistence claims","profiles":[]}
for profile in profiles:
    if profile["id"] not in ids:continue
    entry={**profile,"cases":[]}
    p=root/profile["id"]
    try:
        with native_profile(profile,p) as env:
            mask=geometry_mask(profile["size"],profile["shape"])
            for name,expected,actions in cases:
                result={"case":name,"expected":expected,"actions":actions,"status":"failed"}
                log=p/(name+".log"); png=p/(name+".png")
                try:
                    with log.open("wb") as stream:
                        proc=subprocess.Popen([str(probe),"--exact-adaptive",str(driver),str(contract),str(png),expected,*actions],env=env,stdout=stream,stderr=subprocess.STDOUT,start_new_session=True)
                        try:rc=proc.wait(timeout=90)
                        except subprocess.TimeoutExpired:
                            os.killpg(proc.pid,signal.SIGTERM)
                            try:proc.wait(timeout=5)
                            except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);proc.wait()
                            rc=124
                    result["exit"]=rc
                    result["log_sha256"]=hashlib.sha256(log.read_bytes()).hexdigest()
                    if rc:raise RuntimeError("native route refused or action failed")
                    trace=log.read_text()
                    assert f'verified result "{expected}"' in trace
                    assert "native accessible buttons missing or misnamed" not in trace
                    for action in actions:
                        if action.startswith("touch:"):
                            assert f'native synthetic touch action "{action[6:]}"' in trace,action
                    actual=Image.open(png).convert("RGBA")
                    assert actual.size==tuple(profile["size"])
                    captions=[json.loads(line.split("native visible caption contrast ",1)[1]) for line in trace.splitlines() if "native visible caption contrast " in line]
                    assert any(x["text"]==expected and x["contrast"]>=4.5 and x["ink_pixels"]>=4 for x in captions),"expected state not visibly rendered"
                    raw=hashlib.sha256(png.read_bytes()).hexdigest()
                    actual.putalpha(mask)
                    derivative=p/(name+".mask-diagnostic.png")
                    actual.save(derivative)
                    result.update(status="pass",raw_sha256=raw,mask_diagnostic_sha256=hashlib.sha256(derivative.read_bytes()).hexdigest(),captions=captions)
                except Exception as exc:result["failure"]=str(exc)
                entry["cases"].append(result)
                print(profile["id"],name,result["status"],result.get("failure",""),flush=True)
    except Exception as exc:entry["failure"]=str(exc)
    manifest["profiles"].append(entry)
    (root/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
passed=sum(c["status"]=="pass" for p in manifest["profiles"] for c in p["cases"])
print(f"{passed}/{len(ids)*len(cases)} actual native navigation cases passed")
raise SystemExit(0 if passed==len(ids)*len(cases) else 1)
