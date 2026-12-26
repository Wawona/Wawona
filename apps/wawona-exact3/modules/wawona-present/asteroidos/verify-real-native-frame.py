#!/usr/bin/env python3
"""Real pinned WawonaCore guest and wl_shm client -> native Qt provider.
Never writes the bridge pool or creates a frame. No live user machine/contact.
"""
import hashlib,json,os,re,secrets,subprocess,sys,tempfile,threading,time
from pathlib import Path

host,guest,client,probe,out=map(lambda x:Path(x).resolve(),sys.argv[1:])
out.mkdir(parents=True,exist_ok=True)
token=secrets.token_hex(24)
jobs=[]
class Job:
    def __init__(self,name,args,env=None):
        self.name=name
        self.path=out/(name+".log")
        self.log=""
        self.process=subprocess.Popen(list(map(str,args)),env=env,stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,text=True,bufsize=1)
        jobs.append(self)
        def read():
            with self.path.open("w") as file:
                for line in self.process.stdout:
                    line=line.replace(token,"[redacted]")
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
            "--ws-session",session,"--ws-token",token])
        port=await_condition(lambda:re.search(r"ws listening ws://127\.0\.0\.1:(\d+)/ws/<session>",h.log),[h],"real scoped host listener").group(1)
        await_condition(lambda:"listening control=" in h.log,[h],"actual Unix listener")
        g=Job("guest",[guest,"--control",control,"--pool",pool,"--runtime-dir",runtime])
        await_condition(lambda:"scope=one-cpu-surface read-only" in g.log,[h,g],"actual read-only Wawona Wayland socket")
        environment={k:v for k,v in os.environ.items() if not k.startswith("WWN_WEB_") and not k.startswith("WAWONA_NATIVE_FRAME_TOKEN")}
        endpoint=f"ws://127.0.0.1:{port}/ws/{session}"
        p=Job("native",[probe,endpoint,session,out],{**environment,"WAWONA_NATIVE_FRAME_TOKEN":token})
        await_condition(lambda:"wrong token refused with no frame" in p.log and "authorized awaiting actual client frame" in p.log,[h,g,p],"actual scoped authentication")
        c=Job("client",[client],{**environment,"XDG_RUNTIME_DIR":str(runtime),"WAYLAND_DISPLAY":"wawona-web-0"})
        await_condition(lambda:"actual first native client frame correct" in p.log and "actual second native client frame correct" in p.log,[h,g,p,c],"actual native first and second client pixels")
        await_condition(lambda:"actual yellow commit" in c.log and "actual quadrant commit after release" in c.log,[h,g,p,c],"actual client causal receipts")
        g.stop() # producer drops -> authenticated viewer must clear the native frame.
        assert p.process.wait(15)==0,"native viewer did not verify revocation"
        p.thread.join(timeout=2)
        assert "actual producer revocation cleared native frame" in p.log
finally:
    for job in reversed(jobs):job.stop()

files=["first.png","quadrants.png","revoked.png","host.log","guest.log","client.log","native.log"]
receipt={"scope":"actual read-only Linux WawonaCore xdg-shell/wl_shm client to native desktop Qt Wawona provider",
    "actual_client_commits":2,"wrong_token_refused":True,"revocation_cleared":True,
    "input":"not-run","physical_watch":"not-run","gpu":"not-run","files":{f:hashlib.sha256((out/f).read_bytes()).hexdigest() for f in files}}
(out/"receipt.json").write_text(json.dumps(receipt,indent=2)+"\n")
print(json.dumps(receipt,sort_keys=True))
