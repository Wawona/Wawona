"""Verify R3 compiler and executed generic receipts, reconstruct SDK; no framework build."""
import gzip,hashlib,json,os,runpy,shutil,subprocess,tarfile
from pathlib import Path
root=Path.cwd()
exact=root/"exact-candidate"
proof=root/"reflow-prior-evidence"
archive=root/"reflow-prior-compiler/linux-geometry-compiler-receipt.tar.gz"
dest=root/"reflow-verified-compiler"
out=root/"evidence"
commit="05853d1328104ead4fbfe43a0316e78f201ee859"
tree="0c015a60a236861db92cc9e11b02d1926bf882a7"
wawona="ed9e4ecff7e40547ae4a37587b4953efb7886b69"
wawona_tree="b5408b286813d2faabda35874cc696b75f15f9f6"
def digest(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def verify(p,h):
    assert p.is_file() and not p.is_symlink() and digest(p)==h,p
def git(*args):
    return subprocess.check_output(["git","-C",str(exact),*args],text=True).strip()
def verify_manifest(p,sha,count,prefix=""):
    verify(p/"SHA256SUMS",sha)
    seen=set()
    for line in (p/"SHA256SUMS").read_text().splitlines():
        h,name=line.split("  ",1)
        assert name.startswith(prefix)
        name=name.removeprefix(prefix).removeprefix("./")
        rel=Path(name)
        assert not rel.is_absolute() and ".." not in rel.parts and name not in seen
        verify(p/rel,h);seen.add(name)
    assert len(seen)==count and not any(x.is_symlink() for x in p.rglob("*"))
    assert {x.relative_to(p).as_posix() for x in p.rglob("*") if x.is_file()}==seen|{"SHA256SUMS"}
def require_text(p,s):assert p.read_text().strip()==s,p
assert git("rev-parse","HEAD")==commit and git("rev-parse","HEAD^{tree}")==tree
assert not git("status","--porcelain","--untracked-files=no")
verify_manifest(proof,"23f6d20c143407371829c2f501149392a299c0f4230ae59640226408f2ace408",176,"evidence/")
for fname,value in (("exact-sha.txt",commit),("exact-tree.txt",tree),("wawona-source-sha.txt",wawona),("wawona-tree.txt",wawona_tree)):
    require_text(proof/fname,value)
stages=dict(line.split("=",1) for line in (proof/"stage-outcomes.txt").read_text().splitlines())
assert all(stages[k]=="success" for k in ("inputs","generic_split","package","compiler_retention","compiler_upload","fixture","reference","trace"))
assert stages["transport"]=="disabled" and stages["product"]=="failure"
logs={"generic-route-tests.txt":["project::tests::explicit_split_opt_out_is_per_visit_and_preserves_default_projection"],
      "generic-engine-tests.txt":["layout_env_1245::container_units::"+n for n in
          ("explicit_split_opt_out_restores_authored_window_and_native_default","explicit_split_policy_does_not_leak_across_tab_back_and_reopen","explicit_split_policy_restores_all_authored_pane_styles")]}
for name in ("adaptive_split_reprojects_columns_across_min_widths_and_foldable_without_visit_id_churn",
             "per_column_layout_foldable_hinge_native_placeholder_and_rooted_launch_1212_003",
             "split_column_layout_preserves_authored_styles_and_pops_window_intents_fifo"):
    logs["default-"+name+".txt"]=["multi_window_1212::"+name]
for fname,names in logs.items():
    s=(proof/fname).read_text()
    assert s.count("test result: ok. "+str(len(names))+" passed; 0 failed;")==1
    for name in names:assert s.count("test "+name+" ... ok")==1
    shutil.copy2(proof/fname,out/("retained-"+fname))
assert sum(map(len,logs.values()))==7
flags="--cfg exact_native --cfg exact_scene_admission"
require_text(proof/"generic-split-rustflags.txt",flags)
verify(archive,"048afc1137801bcd9682847feb525066b185ba8ec745f121e1a70dc96ce601a8")
assert archive.stat().st_size==100798702
h=hashlib.sha256();length=0
with gzip.open(archive,"rb") as f:
    for chunk in iter(lambda:f.read(1024*1024),b""):
        length+=len(chunk);assert length<=415385600;h.update(chunk)
raw=h.hexdigest()
assert length==415385600 and raw=="4c902255c7ec73d44eb38b224d9674533e97107deaccb404f2f26618578ff1e5"
assert not dest.exists() and not dest.is_symlink();dest.mkdir(mode=0o700)
with tarfile.open(archive,"r:gz") as t:
    members=t.getmembers()
    assert all((m.isdir() or m.isfile()) and not Path(m.name).is_absolute() and ".." not in Path(m.name).parts for m in members)
    assert len({m.name for m in members})==len(members)
    t.extractall(dest,filter="data")
verify_manifest(dest,"a46ad6f241c33ada26d779e580732fa3d8f2a90a839bf99417d0f88f8cc347f8",17)
for name in ("exact-sha.txt","exact-tree.txt","wawona-source-sha.txt","wawona-tree.txt","source-inputs.txt","toolkit.txt","exact-rustc.txt","sdk.json","fixture-host-rustflags.txt","fixture-host-protocol.txt","exact-host-sha256.txt"):
    assert (dest/name).read_bytes()==(proof/name).read_bytes(),name
for line in (dest/"source-inputs.txt").read_text().splitlines():
    h,name=line.split("  ",1);verify(root/name,h)
assert (out/"exact-rustc.txt").read_bytes()==(dest/"exact-rustc.txt").read_bytes()
assert (out/"toolkit.txt").read_bytes()==(dest/"toolkit.txt").read_bytes()
require_text(dest/"fixture-host-rustflags.txt",flags)
assert "Finished `dev` profile" in (dest/"cli-build.txt").read_text() and "Finished `dev` profile" in (dest/"fixture-host-build.txt").read_text()
debug=dest/"target/debug"
expected={"exact":"ccbe50e58d98b24c0e98897bf07ecfb7505ad6ee2f7db4cc5f1e4b1b204bed2a",
          "exact-linux-desktop":"9488c7e4556bb5da88d3ef1db753b8c271e7bfe3cc36b30a0cfd32a0a2b41283",
          "linux-sdk/script-Provider.lock":"0f183268c99c850b75a70d40e15ddb765d9ca642f9dd2c5f65ce9faaeb1b604a",
          "linux-sdk-receipt.json":"fe9f5feed56035146870d1f2aad0cdfbe21dd8decd6240d528c2cec267457259"}
for name,h in expected.items():verify(debug/name,h)
receipt=json.loads((debug/"linux-sdk-receipt.json").read_text())
assert receipt["source"]==commit and receipt["binarySha256"]==expected["exact"] and receipt["lockSha256"]==expected["linux-sdk/script-Provider.lock"]
assert receipt["features"]==["desktop","script"] and receipt["target"]=="x86_64-unknown-linux-gnu" and receipt["lock"]=="script-Provider.lock"
assert receipt["treeSha256"]=="c0aea77f0a4a4e94fa9d2d71a70d18034b3c7dc80b63c1baa2d0de48d8b50dbd"
target=exact/"target/debug"
assert not target.exists() and not target.is_symlink()
target.mkdir(parents=True);sdk=target/"linux-sdk";sdk.mkdir()
proc=subprocess.Popen(["git","-C",str(exact),"archive","--format=tar",commit],stdout=subprocess.PIPE)
try:
    with tarfile.open(fileobj=proc.stdout,mode="r|") as tar:tar.extractall(sdk,filter="data")
finally:proc.stdout.close()
assert proc.wait()==0
links=0
for path in sdk.rglob("*"):
    if not path.is_symlink():continue
    to=path.resolve(strict=True)
    assert to.is_relative_to(sdk) and to.is_file()
    data=to.read_bytes();mode=to.stat().st_mode&0o777
    path.unlink();path.write_bytes(data);path.chmod(mode);links+=1
assert links==receipt["materializedLinks"] and not (sdk/"script-Provider.lock").exists()
for name,h in expected.items():
    shutil.copy2(debug/name,target/name);verify(target/name,h)
tree_digest=runpy.run_path(str(exact/"scripts/stage-linux-provider-sdk.py"))["tree_digest"]
assert tree_digest(sdk)==receipt["treeSha256"]
for name in ("exact","exact-linux-desktop"):
    assert os.access(target/name,os.X_OK)
    with (target/name).open("rb") as f: header=f.read(20)
    assert header[:6]==b"\x7fELF\x02\x01" and int.from_bytes(header[16:18],"little") in (2,3) and int.from_bytes(header[18:20],"little")==62
protocol=subprocess.check_output([str(target/"exact-linux-desktop"),"--protocol"],text=True)
assert protocol==(dest/"fixture-host-protocol.txt").read_text()
for name in ("exact-host-sha256.txt","fixture-host-rustflags.txt","fixture-host-protocol.txt","cli-build.txt","fixture-host-build.txt"):
    shutil.copy2(dest/name,out/("retained-"+name))
shutil.copy2(dest/"exact-host-sha256.txt",out/"exact-host-sha256.txt")
(out/"reused-compiler-gate.json").write_text(json.dumps({"source":commit,"tree":tree,"previousRun":52731966541,
    "executedPreviouslyGenericTests":7,"newFrameworkCompile":False,"target":receipt["target"],"sdkTree":receipt["treeSha256"],
    "compilerArtifact":18232279414,"geometryArtifact":18234137919,"rawCompilerSha256":raw,"result":"verified retained exact closure"},indent=2)+"\n")
