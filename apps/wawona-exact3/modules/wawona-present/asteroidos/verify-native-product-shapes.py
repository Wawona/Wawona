#!/usr/bin/env python3
"""Real product, provider, actual WawonaCore/client across pinned watch profiles.
Raw Qt screenshots are preserved; alpha masks are diagnostics only. A refusal
is a failed profile, never substituted with an independent or CPU render.
"""
import hashlib,json,math,os,re,signal,subprocess,sys
from pathlib import Path
from PIL import Image,ImageChops
from native_geometry_gate import measured_viewport
if len(sys.argv)!=8:raise SystemExit("usage: EXACT_NATIVE_DIR HOST GUEST CLIENT PROBE DRIVER CONTRACT")
native,host,guest,client,probe,driver,contract=map(lambda s:Path(s).resolve(),sys.argv[1:])
sys.path.insert(0,str(native))
from shape_fixture import native_profile,geometry_mask
profiles=json.loads((native/"watch-profiles.json").read_text())["profiles"]
out=Path(os.environ["WWN_SHAPE_EVIDENCE"]).resolve()
out.mkdir(parents=True,exist_ok=True)
script=Path(__file__).with_name("verify-real-native-frame.py").resolve()
baseline=json.loads((Path(__file__).with_name("form-factor-baseline-046.json")).read_text())
assert set(baseline["profiles"])=={p["id"] for p in profiles}
manifest={"baseline":baseline["source"],"scope":"actual shared Wawona Contract and real Wayland client on pinned desktop Qt QPA device profiles; not physical watch","profiles":[]}
for profile in profiles:
    directory=out/profile["id"]
    entry={**profile,"status":"failed"}
    try:
        with native_profile(profile,directory) as env:
            log=directory/"harness.log"
            with log.open("wb") as stream:
                process=subprocess.Popen([sys.executable,str(script),str(host),str(guest),str(client),str(probe),
                    str(directory),str(driver),str(contract),"--touch-cancel"],env=env,stdout=stream,
                    stderr=subprocess.STDOUT,start_new_session=True)
                try:code=process.wait(timeout=90)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid,signal.SIGTERM)
                    try:process.wait(timeout=5)
                    except subprocess.TimeoutExpired:os.killpg(process.pid,signal.SIGKILL);process.wait()
                    code=124
            entry["exit"]=code
            entry["harness_sha256"]=hashlib.sha256(log.read_bytes()).hexdigest()
            if code:
                print(f"{profile['id']} refused exit={code}",flush=True)
                raise RuntimeError("native harness refused or failed")
            receipt=json.loads((directory/"receipt.json").read_text())
            assert receipt["actual_client_commits"]==5 and receipt["held_touch_cancel"] and receipt["stale_release_suppressed"]
            assert receipt["revocation_cleared"] and receipt["product_mount_return"]
            for name,digest in receipt["files"].items():
                assert hashlib.sha256((directory/name).read_bytes()).hexdigest()==digest
            trace=(directory/"native.log").read_text()
            rects=[measured_viewport(trace,name) for name in ("product-first","product-quadrants","product-pointer","product-touch","product-touch-cancel","product-revoked")]
            assert len(set(rects))==1
            x,y,w,h=rects[0]
            mask=geometry_mask(profile["size"],profile["shape"])
            assert w>=40 and h>=40 and 0<=x<x+w<=mask.width and 0<=y<y+h<=mask.height
            # Rust admission checked shared exact geometry before mounting.
            # Independently verify the actual Qt viewport against the
            # physical silhouette, not merely an after-the-fact mask.
            assert mask.crop((x,y,x+w,y+h)).getextrema()==(255,255),"native viewport crosses silhouette"
            labels=[json.loads(line.split("native visible caption contrast ",1)[1]) for line in trace.splitlines()
                if "native visible caption contrast " in line]
            assert any(r["text"]=="Machines" and r["ink_pixels"]>=4 and r["contrast"]>=4.5 for r in labels),"Machines return not visibly proved"
            active_titles=[json.loads(line.split("native active title receipt ",1)[1]) for line in trace.splitlines()
                if "native active title receipt " in line]
            assert len(active_titles)==1,"active native title receipt missing or ambiguous"
            title=active_titles[0]
            assert title["title"]==title["accessible"]=="Apple Container" and title["elide"]==1 and title["clip"]
            # Measure actual client-colored pixels, not merely the native
            # view container. The uniform causal cancellation frame is a
            # real wl_shm commit, so its exact-color extent is measurable.
            blue=Image.open(directory/"product-touch-cancel.png").convert("RGB")
            red,green,channel=blue.split()
            blue_mask=ImageChops.multiply(ImageChops.multiply(red.point(lambda v:255 if v==0 else 0),
                green.point(lambda v:255 if v==128 else 0)),channel.point(lambda v:255 if v==255 else 0))
            box=blue_mask.getbbox()
            assert box is not None,"no actual rendered blue pixels"
            l,t,r,b=box
            bw,bh=r-l,b-t
            count=blue_mask.histogram()[255]
            fit=min(w/96,h/64)
            assert abs(bw-96*fit)<=1.1 and abs(bh-64*fit)<=1.1,"native aspect fit/crop changed"
            assert x<=l<r<=x+w and y<=t<b<=y+h
            assert count>=0.99*bw*bh,"causal pixels unexpectedly occluded"
            old=baseline["profiles"][profile["id"]]
            before=old["actual_drawable_bbox"]
            old_area=(before[2]-before[0])*(before[3]-before[1])
            assert bw*bh>=old_area,"actual client drawable area regressed"
            if profile["id"]=="round-240":
                assert bw*bh>old_area,"constrained round display did not gain actual client area"
            masked={}
            for name,digest in receipt["files"].items():
                if not name.endswith(".png"):continue
                raw=directory/name
                image=Image.open(raw).convert("RGBA")
                assert image.size==tuple(profile["size"])
                image.putalpha(mask)
                derivative=directory/(raw.stem+".mask-diagnostic.png")
                image.save(derivative)
                masked[name]={"raw_sha256":digest,"mask_diagnostic_sha256":hashlib.sha256(derivative.read_bytes()).hexdigest()}
            entry.update(status="pass",viewport=[x,y,w,h],silhouette_pixels=mask.histogram()[255],
                viewport_fraction=w*h/mask.histogram()[255],actual_commits=5,letterbox=receipt["letterbox_scope"],
                touch_expected=receipt["touch_native_expected"],captures=masked,active_title=title,
                actual_drawable_bbox=list(box),exact_blue_pixels=count,baseline_drawable_bbox=before,
                drawable_area_change_percent=100*(bw*bh/old_area-1))
            print(f"{profile['id']} pass {x},{y} {w}x{h}",flush=True)
    except Exception as e:
        entry["failure"]=str(e)
        if (directory/"native.log").exists():
            entry["native_log_sha256"]=hashlib.sha256((directory/"native.log").read_bytes()).hexdigest()
    manifest["profiles"].append(entry)
    (out/"manifest.json").write_text(json.dumps(manifest,indent=2)+"\n")
passed=sum(r["status"]=="pass" for r in manifest["profiles"])
print(f"{passed}/{len(profiles)} actual product form-factor profiles passed")
raise SystemExit(0 if passed==len(profiles) else 1)
