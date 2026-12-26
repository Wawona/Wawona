#!/usr/bin/env python3
"""Real pinned WawonaCore guest and wl_shm client -> native Qt provider.
Never writes the bridge pool or creates a frame. No live user machine/contact.
"""
import hashlib,json,os,re,secrets,subprocess,sys,tempfile,threading,time
from pathlib import Path

if len(sys.argv) not in (6,8,9) or (len(sys.argv)==9 and sys.argv[-1] not in ("--pointer","--touch","--touch-cancel")):
    raise SystemExit("usage: HOST GUEST CLIENT PROBE OUT [PRODUCT_DRIVER PRODUCT_CONTRACT]")
host,guest,client,probe,out=map(lambda x:Path(x).resolve(),sys.argv[1:6])
product_mode=len(sys.argv)>=8
pointer_mode=len(sys.argv)==9
touch_mode=pointer_mode and sys.argv[-1] in ("--touch","--touch-cancel")
cancel_mode=touch_mode and sys.argv[-1]=="--touch-cancel"
if product_mode:
    driver,contract=map(lambda x:Path(x).resolve(),sys.argv[6:8])
out.mkdir(parents=True,exist_ok=True)
token=secrets.token_hex(24)
seat_token=secrets.token_hex(24) if pointer_mode else None
touch_token=secrets.token_hex(24) if touch_mode else None
jobs=[]
class Job:
    def __init__(self,name,args,env=None,pass_fds=()):
        self.name=name
        self.path=out/(name+".log")
        self.log=""
        self.process=subprocess.Popen(list(map(str,args)),env=env,stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,text=True,bufsize=1,pass_fds=pass_fds)
        jobs.append(self)
        def read():
            with self.path.open("w") as file:
                for line in self.process.stdout:
                    line=line.replace(token,"[redacted]")
                    if seat_token:line=line.replace(seat_token,"[redacted]")
                    if touch_token:line=line.replace(touch_token,"[redacted]")
                    self.log=(self.log+line)[-262144:]
                    file.write(line);file.flush()
        self.thread=threading.Thread(target=read,daemon=True);self.thread.start()
    def stop(self):
        if self.process.poll() is None:
            self.process.terminate()
            try:self.process.wait(5)
            except subprocess.TimeoutExpired:self.process.kill();self.process.wait()
        self.thread.join(timeout=2)
def await_condition(test,required,description,limit=30):
    deadline=time.monotonic()+limit
    while time.monotonic()<deadline:
        if any(x.process.poll() is not None for x in required):
            raise RuntimeError(description+": child exited")
        value=test()
        if value:return value
        time.sleep(.025)
    raise RuntimeError("timeout: "+description)
try:
    with tempfile.TemporaryDirectory(prefix="wawona-native-frame-") as temp:
        root=Path(temp);runtime=root/"runtime";runtime.mkdir(mode=0o700)
        os.umask(0o077)
        control=root/"control.sock";pool=root/"pool";session="apple-container"
        h=Job("host",[host,"--control",control,"--pool",pool,"--ws","127.0.0.1:0",
            "--ws-session",session,"--ws-token",token]+(["--ws-seat-grant",f"{session}={seat_token}"] if pointer_mode else [])+(["--ws-touch-grant",f"{session}={touch_token}"] if touch_mode else []))
        port=await_condition(lambda:re.search(r"ws listening ws://127\.0\.0\.1:(\d+)/ws/<session>",h.log),[h],"real scoped host listener").group(1)
        await_condition(lambda:"listening control=" in h.log,[h],"actual Unix listener")
        g=Job("guest",[guest,"--control",control,"--pool",pool,"--runtime-dir",runtime]+(["--pointer-seat"] if pointer_mode else [])+(["--touch-seat"] if touch_mode else []))
        await_condition(lambda:("scope=one-cpu-surface pointer-touch-opt-in" if touch_mode else "scope=one-cpu-surface pointer-opt-in" if pointer_mode else "scope=one-cpu-surface read-only") in g.log,[h,g],"actual read-only Wawona Wayland socket")
        environment={k:v for k,v in os.environ.items() if not k.startswith("WWN_WEB_") and not k.startswith("WAWONA_NATIVE_FRAME_TOKEN")}
        endpoint=f"ws://127.0.0.1:{port}/ws/{session}"
        if product_mode:
            # Native credentials over a one-shot inherited pipe, not argv,
            # QML props, Rust driver environment or a persistent file.
            read_fd,write_fd=os.pipe()
            try:
                os.write(write_fd,json.dumps({"endpoint":endpoint,"session":session,
                    "token":token,"output":str(out),**({"seat_token":seat_token} if pointer_mode else {}),**({"touch_token":touch_token} if touch_mode else {}),**({"cancel_test":True} if cancel_mode else {})}).encode())
                os.close(write_fd);write_fd=-1
                product_home=root/"product-home";product_home.mkdir(mode=0o700)
                p=Job("native",[probe,"--exact-adaptive",driver,contract,out/"product-return.png","",
                    "Start Apple Container","wait:5000"]+(["wait:5000"] if touch_mode else [])+["Close session"],
                    {**environment,"HOME":str(product_home),"XDG_CONFIG_HOME":str(product_home),
                     "XDG_DATA_HOME":str(product_home),"WWN_NATIVE_CREDENTIAL_FD":str(read_fd)},(read_fd,))
            finally:
                os.close(read_fd)
                if write_fd>=0:os.close(write_fd)
            await_condition(lambda:"actual Wawona product native provider mounted" in p.log and
                "actual product native viewer authorized" in p.log,[h,g,p],"actual Wawona product mount and scoped authorization")
        else:
            p=Job("native",[probe,endpoint,session,out],{**environment,"WAWONA_NATIVE_FRAME_TOKEN":token})
            await_condition(lambda:"wrong token refused with no frame" in p.log and "authorized awaiting actual client frame" in p.log,[h,g,p],"actual scoped authentication")
        expected=root/"touch-expected.txt"
        if touch_mode:expected.write_text("48 32\n")
        c=Job("client",[client],{**environment,"XDG_RUNTIME_DIR":str(runtime),"WAYLAND_DISPLAY":"wawona-web-0",**({"WWN_WEB_POINTER_TEST":"1"} if pointer_mode else {}),**({"WWN_WEB_TOUCH_TEST":"1","WWN_BROWSER_TOUCH_EXPECTED":str(expected)} if touch_mode else {}),**({"WWN_WEB_TOUCH_CANCEL_TEST":"1"} if cancel_mode else {})})
        first="actual first product native client frame correct" if product_mode else "actual first native client frame correct"
        second="actual second product native client frame correct" if product_mode else "actual second native client frame correct"
        await_condition(lambda:first in p.log and second in p.log,[h,g,p,c],"actual native first and second client pixels")
        await_condition(lambda:"actual yellow commit" in c.log and "actual quadrant commit after release" in c.log,[h,g,p,c],"actual client causal receipts")
        if pointer_mode:
            await_condition(lambda:"actual native pointer client magenta frame" in p.log and
                "actual wl_pointer press/release triggered magenta commit" in c.log,
                [h,g,p,c],"actual native pointer event caused real client commit")
            assert "actual native wrong seat token refused" in p.log
            assert "actual native separate pointer lease granted" in p.log
            m=re.search(r'actual native product frame viewport QRectF\((-?[\d.]+),(-?[\d.]+) ([\d.]+)x([\d.]+)\) capture "product-pointer"',p.log)
            assert m,"missing measured product viewport"
            _,_,w,h=map(float,m.groups())
            scale=min(w/96,h/64)
            testable=max((w-96*scale)/2,(h-64*scale)/2)>=2-1e-6
            if testable:
                assert "native black letterbox click refused" in p.log
            else:
                assert "native letterbox negative test not applicable" in p.log
                assert os.environ.get("EXACT_WATCH_REFERENCE_SHAPE","square")!="square" or os.environ.get("EXACT_WATCH_REFERENCE_SIZE","240x240")!="240x240","square reference must retain its negative gate"
            assert "actual native QTest pointer press/release sent" in p.log
        if touch_mode:
            await_condition(lambda:"actual native touch client orange frame" in p.log and
                "exact actual wl_touch down/frame/up/frame triggered orange commit without mouse emulation" in c.log,
                [h,g,p,c],"actual native touch callbacks caused real client commit")
            assert "native touch before grant refused without mouse emulation" in p.log
            assert "actual native wrong touch token refused" in p.log
            assert "actual native separate touch granted" in p.log
            assert "actual native QTest single touch down/up sent without mouse emulation" in p.log
        if cancel_mode:
            await_condition(lambda:"actual native cancelled held touch client blue frame" in p.log and
                "actual held wl_touch cancel triggered blue commit" in c.log,
                [h,g,p,c],"actual native held cancellation caused real client blue commit")
            assert "actual native QTest contact held before cancellation" in p.log
            assert "actual Qt window TouchCancel routed to held native view without mouse emulation" in p.log
            assert "native stale release after cancellation suppressed" in p.log
        g.stop() # producer drops -> authenticated viewer and pointer lease must clear.
        assert p.process.wait(15)==0,"native viewer did not verify revocation"
        p.thread.join(timeout=2)
        if product_mode:
            assert "actual product native producer revocation cleared frame" in p.log
            assert "actual Wawona product native provider retired" in p.log
            assert 'native target "Close session"' in p.log and p.log.count('native pair result "Applied"')>=2
            assert (out/"product-return.png").is_file()
        else:
            assert "actual producer revocation cleared native frame" in p.log
finally:
    for job in reversed(jobs):job.stop()

files=["product-first.png","product-quadrants.png","product-revoked.png","product-return.png"] if product_mode else ["first.png","quadrants.png","revoked.png"]
if pointer_mode:files+=["product-pointer.png"]
if touch_mode:files+=["product-touch.png"]
if cancel_mode:files+=["product-touch-cancel.png"]
files+=["host.log","guest.log","client.log","native.log"]
receipt={"scope":"actual Wawona Contract product native mounting on desktop Qt" if product_mode else "actual read-only Linux WawonaCore xdg-shell/wl_shm client to native desktop Qt Wawona provider",
    "actual_client_commits":5 if cancel_mode else 4 if touch_mode else 3 if pointer_mode else 2,"wrong_token_refused":"separately proved by independent provider 037" if product_mode else True,"revocation_cleared":True,
    "product_mount_return":True if product_mode else "not-run",
    "input":"actual native Qt window TouchCancel of held QTest contact, wl_touch cancel causal blue commit, stale release suppressed" if cancel_mode else "actual native Qt offscreen QTest single touch down/up/frame wl_touch causal commit with distinct capability, no mouse emulation" if touch_mode else "actual native Qt offscreen QTest pointer press/release to wl_pointer causal commit" if pointer_mode else "not-run",
    "held_touch_cancel":cancel_mode,"stale_release_suppressed":cancel_mode,"separate_touch_grant":touch_mode,"touch_native_expected":[48,32] if touch_mode else None,
    "separate_pointer_grant":pointer_mode,"letterbox_refused":testable if pointer_mode else False,"letterbox_scope":"verified" if pointer_mode and testable else "not-applicable" if pointer_mode else "not-run","physical_watch":"not-run","gpu":"not-run","files":{f:hashlib.sha256((out/f).read_bytes()).hexdigest() for f in files}}
(out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
print(json.dumps(receipt,sort_keys=True))
