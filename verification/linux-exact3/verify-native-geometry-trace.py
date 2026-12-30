"""Correlate actual captured layout intervals with source-to-GTK trace receipts.
Never treat trace acquisition as visual or functional acceptance.
"""
import json
import hashlib
import re
from pathlib import Path

WIDTHS=(540,900,1280,900,540)
PREFIX=b"exact-gtk-geometry "
STAGES=("worker-scene","scene-end","gtk-before-arrange","gtk-after-arrange","gtk-pending","gtk-after-paint")

def proof(profile,routes):
    log=profile/"launch.log"
    ledger=profile/"layout-ledger.json"
    if not log.is_file() or not ledger.is_file():return {"complete":False,"reason":"missing raw trace or observer ledger"}
    if log.stat().st_size>64*1024*1024:return {"complete":False,"reason":"trace exceeds bounded reader"}
    data=log.read_bytes()
    observations=[r for r in json.loads(ledger.read_text()) if r.get("event")=="stable native layout"]
    expected=[(route,w) for route in routes for w in WIDTHS]
    if [(r["route"],r["width"]) for r in observations]!=expected:return {"complete":False,"reason":"missing expected actual native captures"}
    if b"exact-gtk-geometry truncated" in data:return {"complete":False,"reason":"trace line cap reached"}
    rows=[];used=set()
    for index,obs in enumerate(observations):
        a,b=obs.get("traceLogByteRange",(-1,-1));width=obs["width"]
        image=profile/f"{obs['route']}-{index%len(WIDTHS)}-{width}.png"
        image_bytes=image.read_bytes() if image.is_file() and 8<image.stat().st_size<=16*1024*1024 else b""
        if not image_bytes.startswith(b"\x89PNG\r\n\x1a\n") or hashlib.sha256(image_bytes).hexdigest()!=obs.get("captureSha256"):
            rows.append({"route":obs["route"],"width":width,"complete":False,"reason":"raw screenshot hash mismatch or missing"});continue
        if not 0<=a<b<=len(data):rows.append({"route":obs["route"],"width":width,"complete":False,"reason":"bad capture trace interval"});continue
        lines=[line.decode("utf-8","replace") for line in data[a:b].splitlines() if line.startswith(PREFIX)]
        by_id={};size_edges={}
        for line in lines:
            stage=re.search(r"\bstage=([a-z-]+)",line)
            if not stage:continue
            stage=stage[1];number=re.search(r"\bid=(\d+)\b",line)
            if number:by_id.setdefault(int(number[1]),{}).setdefault(stage,[]).append(line)
            elif stage in ("gtk-adjustment-page-size","worker-action-size"):
                size=re.search(r"\bsize=(\d+),(\d+)\b",line)
                if size and min(map(int,size.groups()))>0:size_edges.setdefault(stage,[]).append(line)
        candidates=[]
        for receipt,st in by_id.items():
            if receipt in used or any(len(st.get(stage,[]))!=1 for stage in STAGES):continue
            if any("truncated=true" in st[stage][0] for stage in STAGES):continue
            paint=st["gtk-after-paint"][0]
            m=re.search(r"\brendered=true window=(\d+),(\d+) body=(\d+),(\d+)",paint)
            if not m or min(map(int,m.groups()))<=0 or abs(int(m[1])-width)>8:continue
            allocated=[l for l in st.get("gtk-after-paint-node",[]) if " allocated=true " in l]
            if not allocated:continue
            counts=(("worker-scene","controls","worker-scene-node"),("scene-end","visited","scene-node"),
                    ("gtk-before-arrange","controls","gtk-before-arrange-node"),("gtk-after-arrange","controls","gtk-after-arrange-node"),
                    ("gtk-pending","sampled_widgets","gtk-after-paint-node"))
            def complete_count(stage,field,children):
                match=re.search(r"\b"+field+r"=(\d+)\b",st[stage][0])
                return bool(match and int(match[1])>0 and int(match[1])==len(st.get(children,[])))
            if not all(complete_count(*entry) for entry in counts):continue
            if [lines.index(st[stage][0]) for stage in STAGES]!=sorted(lines.index(st[stage][0]) for stage in STAGES):continue
            candidates.append((receipt,st,allocated))
        if not candidates or set(size_edges)!={"gtk-adjustment-page-size","worker-action-size"}:
            rows.append({"route":obs["route"],"width":width,"complete":False,"reason":"no new complete mapped receipt or size-edge trace","seenReceipts":list(by_id),"sizeEdges":list(size_edges)});continue
        receipt,st,allocated=max(candidates,key=lambda x:x[0]);used.add(receipt)
        rows.append({"route":obs["route"],"width":width,"complete":True,"receipt":receipt,"range":[a,b],"captureSha256":obs["captureSha256"],
          "renderedNodeAllocations":len(allocated),"rawSceneNodes":len(st["scene-node"]),"sizeEdges":{k:v[-1] for k,v in size_edges.items()},
          "phases":{stage:st[stage][0] for stage in STAGES},"note":"Receipt matched within actual resize/capture interval; not pixel causality or UI acceptance."})
    return {"complete":len(rows)==len(expected) and all(r["complete"] for r in rows),"observations":rows}

if __name__=="__main__":
    evidence=Path("evidence")
    results={"fixture":proof(evidence/"fixture-layout-ui-observer",("fixture",)),"product":proof(evidence/"product-layout-ui-observer",("machines","settings")),"visualAcceptance":False,"noTransport":True}
    (evidence/"native-geometry-trace-coverage.json").write_text(json.dumps(results,indent=2)+"\n")
    assert results["fixture"]["complete"] and results["product"]["complete"],"incomplete actual native geometry trace; raw evidence retained"
