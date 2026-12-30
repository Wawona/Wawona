"""Observer-only native GTK geometry checkpoint. No pointer grant or client click."""
import json
import math
import hashlib
from pathlib import Path
import runpy
import re
import struct
import os
import stat
import zlib
import subprocess
import time

WIDTHS = (540,900,1280,900,540)

def valid_rect(r):
    return isinstance(r,(list,tuple)) and len(r)==4 and all(type(v) in (int,float) and math.isfinite(v) for v in r) and r[2]>0 and r[3]>0

def fixture_frame_geometry(nodes, pixel_estimate, target):
    """Exact named native AX frame sizing; pixel heuristic is only pointer geometry."""
    frame=[r for r in nodes if r["role"]=="frame" and r["name"]=="Flex Scroll Geometry"
           and r["visible"] and r["showing"]]
    if len(frame)!=1 or not valid_rect(frame[0]["window"]):
        raise RuntimeError("missing or ambiguous actual fixture frame allocation")
    rect=frame[0]["window"]
    if tuple(rect)!=(0,0,target,900):
        raise RuntimeError(f"fixture native frame allocation did not settle: {rect}")
    # GTK native frame dimensions are authoritative. Image-derived estimates
    # are still retained, as they locate the visible window for the real
    # Weston drag, not as a substitute for actual allocation.
    return {**pixel_estimate,"pixelEstimate":pixel_estimate.copy(),"width":rect[2],"height":rect[3],
            "nativeFrameWindowCoords":rect,"dimensionSource":"process-scoped AT-SPI WINDOW_COORDS"}

def contains(outer,inner):
    if not valid_rect(outer) or not valid_rect(inner):return False
    x,y,w,h=outer;a,b,c,d=inner
    return a>=x and b>=y and a+c<=x+w and b+d<=y+h

def descendant(node,ancestor):
    p,q=node["path"],ancestor["path"]
    return len(p)>len(q) and p[:len(q)]==q

def common_scroll(nodes,controls,exclude=()):
    owners=[r for r in nodes if r["role"]=="scroll pane" and r["visible"] and r["showing"] and valid_rect(r["window"]) and all(descendant(c,r) for c in controls) and not any(descendant(c,r) for c in exclude if c)]
    # Outermost exclusive inspector owner is the actual viewport, not a nested
    # content scroller that may be taller than (and clipped by) its parent.
    return min(owners,key=lambda r:len(r["path"]),default=None) if controls else None

def fully_contained(nodes,node,frame_name="Wawona"):
    if not node or not node["visible"] or not node["showing"] or not valid_rect(node["window"]):return False
    frames=[r for r in nodes if r["role"]=="frame" and r["name"]==frame_name and descendant(node,r)]
    if len(frames)!=1:return False
    frame=frames[0]
    paths={}
    for r in nodes:
        key=tuple(r["path"])
        if key in paths:return False
        paths[key]=r
    # All prefixes must exist, including the actual named frame and every
    # intermediate owner. A hidden parent invalidates a showing leaf.
    for length in range(len(frame["path"]),len(node["path"])):
        ancestor=paths.get(tuple(node["path"][:length]))
        if not ancestor or not ancestor["visible"] or not ancestor["showing"]:return False
        if ancestor["role"] in ("frame","scroll pane") and not contains(ancestor["window"],node["window"]):return False
    return True

def detail_witness(nodes,route,selected,search=None,profile=None):
    # Do not accept a sidebar label with the same text as a detail heading.
    # AT-SPI showing alone is not proof of clipping containment.
    visible=[r for r in nodes if r["visible"] and r["showing"]]
    def unique(name,role):
        m=[r for r in visible if r["name"]==name and r["role"]==role]
        return m[0] if len(m)==1 else None
    issues=[]
    if route=="machines":
        edit=unique("Edit machine","push button")
        start=unique("Start Bridge","push button") or unique("Focus","push button")
        pane=common_scroll(nodes,[edit,start],(selected,search)) if edit and start else None
        headings=[r for r in visible if r["name"]==(profile["title"] if profile else "Desktop Linux") and r["role"]=="heading" and pane and descendant(r,pane) and (not selected or not descendant(r,selected))]
        title=headings[0] if len(headings)==1 else None
        if not edit or not start:issues.append("missing unique detail actions")
        if not fully_contained(nodes,edit) or not fully_contained(nodes,start):issues.append("detail actions outside native visible scroll extent")
        setting=None
    else:
        setting=unique("Force Server-Side Decorations","check box")
        pane=common_scroll(nodes,[setting],(selected,)) if setting else None
        headings=[r for r in visible if r["name"]=="Display" and r["role"]=="heading" and pane and valid_rect(r["window"]) and (not selected or not descendant(r,selected))
                  and r["path"][:len(pane["path"])-1]==pane["path"][:-1]
                  and r["window"][0]>=pane["window"][0] and r["window"][0]<pane["window"][0]+pane["window"][2]]
        title=headings[0] if len(headings)==1 else None
        if not fully_contained(nodes,setting):issues.append("setting outside native visible scroll extent")
    # A native scroll pane shared with the sidebar is the outer viewport,
    # not an inspector; it must not qualify as a detail owner.
    if not pane or (selected and descendant(selected,pane)) or (search and descendant(search,pane)):
        issues.append("missing exclusive native detail scroll pane")
        pane=None
    if pane and not fully_contained(nodes,pane):issues.append("detail native viewport outside frame/ancestor")
    title_ok=bool(pane and title and fully_contained(nodes,title) and title["window"][0]>=pane["window"][0] and title["window"][0]+title["window"][2]<=pane["window"][0]+pane["window"][2])
    if not title_ok:issues.append("missing or clipped explicit detail heading")
    strict=None
    if route=="machines" and profile:
        strict=strict_header_witness(nodes,selected,pane,profile)
        issues.extend(strict["issues"])
    return {"pane":pane,"title":title,"titleQualified":title_ok,"setting":setting,"headerWitness":strict,
            "settingQualified":route=="settings" and fully_contained(nodes,setting),
            "geometryIssues":issues,"geometryQualified":not issues}

PROFILES = {
    "Desktop Linux": {"row":"Desktop Linux, Remote","title":"Desktop Linux","subtitle":"pairing helper · bridge",
        "buttons":(("Unpin","Unpin"),("Edit machine","Edit…"),("Start Bridge","Start Bridge"),("Edit tags","Tags…")),
        "bottom":"Trusted Linux desktop runs the pairing helper. Wayland guests stream over Wawona bridge.",
        "help":"Guest must connect to this device"},
    "Lab box": {"row":"Lab box, Remote","title":"Lab box","subtitle":"ssh · bridge advanced",
        "buttons":(("Pin","Pin"),("Edit machine","Edit…"),("Start Bridge","Start Bridge"),("Edit tags","Tags…")),
        "bottom":"Advanced: SSH reachability then bridge tunnel. Power users only.",
        "help":"Guest must connect to this device"},
}
STRESS = {"row":"Sehr lange Maschine für grafische Anwendungen","title":"Sehr lange Maschine für grafische Anwendungen","subtitle":"Ausführliche sichere Verbindung über die Brücke",
    "buttons":(("Anheften entfernen","Anheften entfernen"),("Maschine bearbeiten","Maschine bearbeiten"),
               ("Sichere Verbindung öffnen","Sichere Verbindung öffnen"),("Schlagwörter bearbeiten","Schlagwörter bearbeiten")),
    "bottom":"Below the fold","help":"Eine ausführliche Beschreibung der Verbindung bleibt vollständig lesbar."}

def strict_header_witness(nodes, selected, pane, profile, frame_name="Wawona"):
    """Actual mounted caption and header-associated identity bounds; not glyph raster proof."""
    issues=[]
    def visible(n): return n.get("visible") and n.get("showing")
    def unique(pred):
        matches=[n for n in nodes if visible(n) and pred(n)]
        return matches[0] if len(matches)==1 else None
    def admitted(n):
        return bool(pane and n and descendant(n,pane) and fully_contained(nodes,n,frame_name)
                    and contains(pane["window"],n["window"]))
    row_ok=bool(selected and selected["name"]==profile["row"] and fully_contained(nodes,selected,frame_name)
                and pane and not descendant(selected,pane))
    if not row_ok:issues.append("selected identity or sidebar owner missing")
    if not pane or not fully_contained(nodes,pane,frame_name):issues.append("missing contained detail pane")
    title=unique(lambda n:n["name"]==profile["title"] and n["role"]=="heading" and pane and descendant(n,pane))
    if not admitted(title):issues.append("missing, duplicate, or clipped explicit identity heading")
    commands={}
    for name,caption in profile["buttons"]:
        action=unique(lambda n:n["name"]==name and n["role"]=="push button" and pane and descendant(n,pane))
        child=unique(lambda n:n["name"]==caption and n["role"]=="label" and action and descendant(n,action))
        ok=bool(admitted(action) and admitted(child) and contains(action["window"],child["window"]))
        commands[name]={"action":action,"caption":child,"qualified":ok}
        if not ok:issues.append("missing, duplicate, clipped action or complete caption: "+name)
    # The same subtitle can occur in Connection; only actual header order,
    # alignment and immediate adjacency qualify, not a later endpoint.
    action_paths=[v["action"]["path"] for v in commands.values() if v["action"]]
    first=min(action_paths) if action_paths else None
    subtitle=unique(lambda n:n["name"]==profile["subtitle"] and n["role"]=="label" and pane and descendant(n,pane)
                     and title and first and title["path"]<n["path"]<first
                     and valid_rect(title["window"]) and valid_rect(n["window"])
                     and n["window"][0]==title["window"][0]
                     and 0<=n["window"][1]-(title["window"][1]+title["window"][3])<=12)
    if not admitted(subtitle):issues.append("missing, duplicate, or clipped header-associated subtitle")
    help_label=unique(lambda n:n["name"]==profile["help"] and n["role"]=="label" and pane and descendant(n,pane))
    if not admitted(help_label):issues.append("missing or clipped connection help label")
    return {"qualified":not issues,"issues":issues,"title":title,"subtitle":subtitle,
            "commands":commands,"help":help_label,"selected":selected,"glyphRasterAcceptance":False}

def stable_tree_hash(nodes):
    fields=("path","name","role","window","selected","checked","focused","expanded",
            "enabled","description","visible","showing")
    values=[[r.get(k) for k in fields] for r in nodes]
    return hashlib.sha256(json.dumps(values,separators=(",",":"),ensure_ascii=False).encode()).hexdigest()

def capture_native_fixture(shot,path,capture_id,trace,nodes_before):
    """One actual new root-window screenshot, never an existing evidence file."""
    path=Path(path)
    if path.exists() or path.is_symlink():raise RuntimeError("capture path already exists")
    trace_end=trace.stat().st_size
    start_wall=time.time_ns();start_mono=time.monotonic_ns()
    shot(path)
    end_mono=time.monotonic_ns();end_wall=time.time_ns()
    st=path.lstat()
    if not stat.S_ISREG(st.st_mode) or st.st_nlink!=1 or not start_wall<=st.st_mtime_ns<=end_wall or end_mono<=start_mono:
        raise RuntimeError("stale/nonregular native capture")
    return {"id":capture_id,"file":path.name,"inode":st.st_ino,"device":st.st_dev,"mtimeNs":st.st_mtime_ns,
            "size":st.st_size,"wallStartNs":start_wall,"wallEndNs":end_wall,"monoStartNs":start_mono,"monoEndNs":end_mono,
            "traceEndBeforeShot":trace_end,"beforeTreeSha256":stable_tree_hash(nodes_before)}

def valid_native_png(capture,meta,expected_id,expected_sha,screen,nodes,decode_pixels):
    """Strict PNG framing/CRC plus actual complete existing ImageMagick decode."""
    try:
        if meta.get("id")!=expected_id or meta.get("file")!=capture.name:return False
        st=capture.lstat()
        if not stat.S_ISREG(st.st_mode) or st.st_nlink!=1 or (st.st_ino,st.st_dev,st.st_size,st.st_mtime_ns)!=(meta["inode"],meta["device"],meta["size"],meta["mtimeNs"]):return False
        if not 8<st.st_size<=16*1024*1024 or not meta["wallStartNs"]<=st.st_mtime_ns<=meta["wallEndNs"] or not 0<meta["monoStartNs"]<meta["monoEndNs"]:return False
        if meta["beforeTreeSha256"]!=stable_tree_hash(nodes) or meta["afterTreeSha256"]!=stable_tree_hash(nodes):return False
        image=capture.read_bytes()
        if not image.startswith(b"\x89PNG\r\n\x1a\n") or hashlib.sha256(image).hexdigest()!=expected_sha:return False
        pos=8;dimensions=None;seen_data=False;ended=False
        while pos<len(image):
            if pos+12>len(image):return False
            length=struct.unpack(">I",image[pos:pos+4])[0];kind=image[pos+4:pos+8];finish=pos+12+length
            if finish>len(image):return False
            payload=image[pos+8:pos+8+length]
            if zlib.crc32(kind+payload)&0xffffffff!=struct.unpack(">I",image[pos+8+length:finish])[0]:return False
            if pos==8:
                if kind!=b"IHDR" or length!=13:return False
                dimensions=struct.unpack(">II",payload[:8])
                if dimensions!=tuple(screen) or not (0<dimensions[0]<=8192 and 0<dimensions[1]<=8192):return False
            elif kind==b"IHDR":return False
            if kind==b"IDAT":seen_data=True
            if kind==b"IEND":
                if length!=0 or finish!=len(image):return False
                ended=True;break
            pos=finish
        if not ended or not seen_data:return False
        w,h,pixels=decode_pixels(capture)
        return (w,h)==tuple(screen) and len(pixels)==w*h*3
    except (OSError,ValueError,RuntimeError,KeyError,TypeError,struct.error,subprocess.CalledProcessError):return False

def qualify_fixture_scalar_header(header,nodes,pane,capture,expected_sha,trace,begin,end,width,meta,expected_id,screen,decode_pixels,baseline=None):
    """Only real text-only native scalar snapshots can replace the AX child.

    The AX action still has to be individually named, unique, mapped and
    fully contained. Correlate the latest actual frame/visit/target to the
    same screenshot hash, exact GTK allocation and authored Text child.
    Existing product (icon+text) gates never enter this helper.
    """
    from copy import deepcopy
    result=deepcopy(header)
    failed=lambda reason:{**result,"qualified":False,"scalarSnapshotProof":{"qualified":False,"reason":reason}}
    if not pane or not fully_contained(nodes,pane,"Flex Scroll Geometry"):
        return failed("no actual exclusive fixture pane")
    if not trace.is_file() or not valid_native_png(capture,meta,expected_id,expected_sha,screen,nodes,decode_pixels):
        return failed("missing/stale/malformed actual screenshot, decode, dimensions or capture identity")
    # Evidence must have been emitted before the new screenshot, not afterward.
    if trace.stat().st_size>64*1024*1024 or not 0<=begin<meta.get("traceEndBeforeShot",-1)<=end<=trace.stat().st_size:
        return failed("bad actual capture interval")
    end=meta["traceEndBeforeShot"]
    with trace.open("rb") as source:
        source.seek(begin);raw=source.read(end-begin)
    if b"exact-gtk-geometry truncated" in raw or b"stage=gtk-native-scroll-truncated" in raw:return failed("truncated native trace")
    if not raw.endswith(b"\n"):return failed("partial native trace line at capture boundary")
    prefix=b"exact-gtk-geometry "
    try:lines=[l.decode("utf-8") for l in raw.splitlines() if l.startswith(prefix)]
    except UnicodeDecodeError:return failed("malformed native geometry trace")
    by_id={}
    # Reject actual host diagnostics even if they have no id= field (for
    # example the stale=true pending=… painted=… receipt). Do not silently
    # choose an older successful row while a failed/unknown one is present.
    sized={"gtk-adjustment-page-size","worker-action-size"}
    identified={"worker-scene":("controls=","truncated="),"worker-scene-node":("target=","control_rect="),
                "scene-node":("node=","generation=","parent=","local_rect="),"scene-end":("visited=","truncated="),
                "gtk-before-arrange":("controls=","truncated="),"gtk-after-arrange":("controls=","truncated="),
                "gtk-before-arrange-node":("target=","rect="),"gtk-after-arrange-node":("target=","rect="),
                "gtk-pending":("sampled_widgets=","truncated="),"gtk-after-paint":("rendered=","window=","body="),
                "gtk-after-paint-node":("target=","allocated=","bounds=","allocation="),
                "gtk-after-paint-caption":("target=","valid=","allocation=","caption_box=","ink=","logical=","lines=","ellipsized="),
                "gtk-native-scroll-baseline":("signature=",),
                "gtk-native-scroll-request":("native_epoch=","requested=","signature="),
                "gtk-native-scroll-painted":("native_epoch=","window=","body=","signature="),
                "gtk-native-scroll-caption":("native_epoch=","target=","valid=","bounds=","allocation=","caption_box=","ink=","logical=","lines=","ellipsized=")}
    for line in lines:
        if any(flag in line for flag in (" stale=true "," reason=retired-"," truncated=true"," rendered=false"," absent_scene_node=true")):
            return failed("stale/retired/truncated native diagnostic in capture interval")
        if not re.fullmatch(r"exact-gtk-geometry t_us=\d+ stage=[a-z-]+ .+",line):
            return failed("unknown/partial native diagnostic in capture interval")
        stage=re.search(r"\bstage=([a-z-]+) ",line)[1]
        if stage in sized:
            if not re.search(r"\bsize=\d+,\d+$",line):return failed("partial native size diagnostic")
            continue
        m=re.search(r"\bstage=([a-z-]+) id=(\d+)\b",line)
        if stage not in identified or not m or int(m[2])<=0 or any(f" {field}" not in line for field in identified[stage]):
            return failed("unknown/partial native receipt diagnostic")
        by_id.setdefault(int(m[2]),{}).setdefault(m[1],[]).append(line)
    def four(raw):
        try:r=tuple(float(v.strip()) for v in raw.split(","))
        except ValueError:return None
        return r if valid_rect(r) else None
    def field(line,key):
        m=re.search(r"\b"+key+r"=\(([^()]*)\)",line)
        return four(m[1]) if m else None
    def target_of(line):
        m=re.search(r"\btarget=\((\d+), (\d+), (\d+)\)",line)
        return tuple(map(int,m.groups())) if m else None
    if baseline is not None:
        immutable=baseline.get("scalarSnapshotProof",{})
        rid=immutable.get("nativeReceipt")
        signature=immutable.get("nativeScrollBaseline")
        if not immutable.get("qualified") or not signature or set(by_id)!={rid}:
            return failed("scroll receipt is not the same independently verified immutable revision")
        st=by_id[rid]
        if any(st.get(k) for k in ("worker-scene","gtk-before-arrange","gtk-after-arrange","gtk-after-paint","gtk-native-scroll-baseline")):
            return failed("scroll-only capture unexpectedly changed worker revision")
        req={}
        for line in st.get("gtk-native-scroll-request",[]):
            m=re.search(r"\bnative_epoch=(\d+) requested=(\d+) signature=(.+)$",line)
            if not m or int(m[1]) in req:return failed("ambiguous native scroll request")
            req[int(m[1])]=(int(m[2]),m[3],line)
        if not req or not any(v[1]!=signature for v in req.values()):
            return failed("no actual adjustment movement")
        if list(req)!=sorted(req) or min(req)<=0:return failed("non-monotonic native scroll epoch requests")
        # A later unrequested paint/caption is not evidence of the last
        # requested epoch. Coalesced intermediate requests may lack a paint,
        # but every actual paint and caption must have its own prior request.
        paint_by_epoch={}
        for line in st.get("gtk-native-scroll-painted",[]):
            m=re.search(r"\bnative_epoch=(\d+)\b",line)
            if not m:return failed("partial native scroll paint epoch")
            e=int(m[1])
            if e not in req or e in paint_by_epoch or req[e][0]<=0 or lines.index(req[e][2])>=lines.index(line):
                return failed("unknown/unrequested or duplicate native scroll paint epoch")
            if not line.endswith(" signature="+req[e][1]):return failed("native scroll paint signature differs from request")
            paint_by_epoch[e]=line
        caption_keys=set()
        for line in st.get("gtk-native-scroll-caption",[]):
            m=re.search(r"\bnative_epoch=(\d+)\b",line);t=target_of(line)
            if not m or not t:return failed("partial native scroll caption epoch")
            e=int(m[1]);k=(e,t)
            if e not in paint_by_epoch or k in caption_keys or lines.index(paint_by_epoch[e])>=lines.index(line):
                return failed("unknown/unrequested or duplicate native scroll caption epoch")
            caption_keys.add(k)
        epoch=max(req)
        if req[epoch][0]<=0 or req[epoch][1]!=signature:
            return failed("native restored adjustments do not match baseline")
        paints=[l for l in st.get("gtk-native-scroll-painted",[]) if re.search(rf"\bnative_epoch={epoch}\b",l)]
        if len(paints)!=1 or f"window={width},900 body={width},{int(pane['window'][3])} signature={signature}" not in paints[0] or lines.index(req[epoch][2])>=lines.index(paints[0]):
            return failed("no fresh native after-paint at restored adjustment epoch")
        proof={}
        for name,caption in STRESS["buttons"]:
            command=result["commands"].get(name,{})
            if command.get("qualified") and command.get("caption"):continue
            action=command.get("action")
            prior=baseline.get("commands",{}).get(name,{}).get("nativeScalarWitness")
            if not action or name!=caption or action["name"]!=name or not fully_contained(nodes,action,"Flex Scroll Geometry") or not descendant(action,pane) or not contains(pane["window"],action["window"]) or any(n["role"]=="label" and descendant(n,action) for n in nodes) or not prior:
                return failed("restored action did not retain its exact authored scalar owner: "+name)
            target=tuple(prior["target"])
            found=[l for l in st.get("gtk-native-scroll-caption",[]) if target_of(l)==target and re.search(rf"\bnative_epoch={epoch}\b",l)]
            if len(found)!=1 or lines.index(found[0])<=lines.index(paints[0]) or " valid=true " not in found[0] or not found[0].endswith(" ellipsized=false"):
                return failed("missing/stale/ellipsized fresh native scroll snapshot: "+name)
            line=found[0];b=re.search(r"\bbounds=Some\(\(([^()]*)\)\)",line)
            allocation=field(line,"allocation");box=field(line,"caption_box");ink=field(line,"ink");logical=field(line,"logical")
            count=re.search(r"\blines=(\d+)\b",line)
            if not b or four(b[1])!=tuple(action["window"]) or allocation!=(0,0,*action["window"][2:]) or box!=tuple(prior["captionRect"]) or not contains(allocation,box) or not contains(box,ink) or not contains(box,logical) or not count or int(count[1])!=prior["lines"]:
                return failed("changed allocation/geometry in restored actual caption: "+name)
            proof[name]={**prior,"nativeEpoch":epoch,"actualSnapshot":line,"captureSha256":expected_sha,
                         "traceIntervalSha256":hashlib.sha256(raw).hexdigest(),"ink":ink,"logical":logical}
        if not proof:return failed("no fresh actual native scalar caption")
        for name,w in proof.items():
            issue="missing, duplicate, clipped action or complete caption: "+name
            if result["issues"].count(issue)!=1:return failed("original restored failure identity changed")
            result["issues"].remove(issue);result["commands"][name].update(qualified=True,nativeScalarWitness=w)
        result["qualified"]=not result["issues"]
        result["scalarSnapshotProof"]={"qualified":result["qualified"],"nativeReceipt":rid,"nativeEpoch":epoch,
            "nativeScrollBaseline":signature,"traceRange":[begin,end],"captureSha256":expected_sha,
            "commandCount":len(proof),"rawTraceIntervalSha256":hashlib.sha256(raw).hexdigest(),
            "note":"Fresh actual native after-paint with same independently proven immutable worker receipt."}
        return result
    painted=[receipt for receipt,st in by_id.items() if st.get("gtk-after-paint")]
    if not painted:return failed("no new painted native receipt")
    rid=max(painted);st=by_id[rid]
    if rid!=max(by_id):return failed("newer native receipt not yet painted")
    stages=("worker-scene","scene-end","gtk-before-arrange","gtk-after-arrange","gtk-pending","gtk-after-paint")
    if any(len(st.get(stage,[]))!=1 for stage in stages) or any("truncated=true" in st[stage][0] for stage in stages):
        return failed("incomplete latest native receipt")
    if [lines.index(st[stage][0]) for stage in stages]!=sorted(lines.index(st[stage][0]) for stage in stages):
        return failed("out-of-order native receipt")
    for start,count_field,children in (("worker-scene","controls","worker-scene-node"),("scene-end","visited","scene-node"),
                                ("gtk-before-arrange","controls","gtk-before-arrange-node"),
                                ("gtk-after-arrange","controls","gtk-after-arrange-node"),("gtk-pending","sampled_widgets","gtk-after-paint-node")):
        m=re.search(r"\b"+count_field+r"=(\d+)\b",st[start][0])
        if not m or int(m[1])<=0 or int(m[1])!=len(st.get(children,[])):
            return failed("incomplete node ledger: "+start)
    expected=f"rendered=true window={width},900 body={width},{int(pane['window'][3])} "
    if expected not in st["gtk-after-paint"][0]:
        return failed("latest viewport or native paint mismatch")
    def f32(n):return struct.unpack("f",struct.pack("f",n))[0]
    def pixel(n):return math.floor(n+.5) if n>=0 else math.ceil(n-.5)
    def snap(r):
        if not valid_rect(r):return None
        x,y,w,h=r;left,top=pixel(x),pixel(y)
        try:return left,top,pixel(f32(x+w))-left,pixel(f32(y+h))-top
        except (OverflowError,struct.error):return None
    baseline_rows=st.get("gtk-native-scroll-baseline",[])
    if len(baseline_rows)!=1 or lines.index(baseline_rows[0])<=lines.index(st["gtk-after-paint"][0]) or " signature=" not in baseline_rows[0]:
        return failed("missing actual immutable receipt native adjustment baseline")
    scroll_signature=baseline_rows[0].split(" signature=",1)[1]
    if not scroll_signature or any(st.get(k) for k in ("gtk-native-scroll-request","gtk-native-scroll-painted","gtk-native-scroll-caption")):
        return failed("native scrolling changed after the immutable baseline capture")
    proof={}
    for name,caption in STRESS["buttons"]:
        command=result["commands"].get(name,{})
        if command.get("qualified") and command.get("caption"):
            # A genuine retained Label already passes the original strict
            # rule. Scalar proof is only needed for actual no-child buttons.
            continue
        action=command.get("action")
        if name!=caption or not action or action["name"]!=name or not fully_contained(nodes,action,"Flex Scroll Geometry") or not descendant(action,pane) or not contains(pane["window"],action["window"]):
            return failed("missing/ambiguous/clipped exact scalar action: "+name)
        if any(n["role"]=="label" and descendant(n,action) for n in nodes):
            return failed("retained label must satisfy original rule: "+name)
        matching=[]
        for line in st.get("gtk-after-paint-node",[]):
            bounds=re.search(r"\bbounds=Some\(\(([^()]*)\)\)",line)
            if bounds and four(bounds[1])==tuple(action["window"]) and " allocated=true " in line and " mapped=true visible=true reached_root=true ancestors_showing=true " in line:
                matching.append(line)
        if len(matching)!=1:return failed("ambiguous native allocation: "+name)
        native_size=re.search(r"\ballocation=(\d+),(\d+)\b",matching[0])
        if not native_size or tuple(map(int,native_size.groups()))!=tuple(action["window"][2:]):
            return failed("actual GTK widget allocation differs from AX bounds: "+name)
        target=target_of(matching[0])
        if not target:return failed("missing native target: "+name)
        owner=target[1]
        worker=[l for l in st.get("worker-scene-node",[]) if target_of(l)==target and " kind=Pressable role=Button hidden=false " in l]
        before=[l for l in st.get("gtk-before-arrange-node",[]) if target_of(l)==target and " kind=Pressable role=Button hidden=false group=false " in l]
        after=[l for l in st.get("gtk-after-arrange-node",[]) if target_of(l)==target and " kind=Pressable role=Button hidden=false group=false " in l]
        scene=[l for l in st.get("scene-node",[]) if re.search(rf"\bnode={owner} generation={target[2]}\b",l) and " kind=Some(Pressable) role=Some(Button) " in l]
        children=[l for l in st.get("scene-node",[]) if re.search(rf"\bparent=Some\({owner}\)",l)]
        if not all(len(q)==1 for q in (worker,before,after,scene,children)) or " kind=Some(Text) " not in children[0]:
            return failed("wrong authored scalar ownership: "+name)
        # Same authored owner and measured size across all four boundaries,
        # not an unrelated caption somewhere in the same frame.
        sizes=[field(scene[0],"local_rect"),field(worker[0],"control_rect"),
               field(before[0],"rect"),field(after[0],"rect")]
        if any(r is None or r[2:]!=tuple(action["window"][2:]) for r in sizes):
            return failed("worker/scene/native action size mismatch: "+name)
        raw_rect=field(children[0],"local_rect")
        child_rect=snap(raw_rect)
        text_id=re.search(r"\bnode=(\d+) generation=(\d+)\b",children[0])
        if not child_rect or not text_id or any((t:=target_of(l)) and t[1]==int(text_id[1]) for l in st.get("worker-scene-node",[])):
            return failed("missing delegated authored caption: "+name)
        snapshots=[l for l in st.get("gtk-after-paint-caption",[]) if target_of(l)==target]
        if len(snapshots)!=1 or " valid=true " not in snapshots[0] or not snapshots[0].endswith(" ellipsized=false"):
            return failed("missing/stale/ellipsized actual snapshot: "+name)
        snap_line=snapshots[0];allocation=field(snap_line,"allocation");box=field(snap_line,"caption_box")
        ink=field(snap_line,"ink");logical=field(snap_line,"logical")
        lines_count=re.search(r"\blines=(\d+)\b",snap_line)
        if allocation!=(0,0,*action["window"][2:]) or tuple(child_rect)!=box or not contains(allocation,box) or not contains(box,ink) or not contains(box,logical) or not lines_count or int(lines_count[1])<=0:
            return failed("uncontained full authored glyph extent: "+name)
        if width==540 and name==STRESS["buttons"][2][0] and int(lines_count[1])<=1:
            return failed("narrow long primary command did not wrap")
        proof[name]={"target":target,"receipt":rid,"authoredChild":tuple(map(int,text_id.groups())),
                     "actualNativeAllocation":matching[0],"actualSnapshot":snap_line,"authoredScene":children[0],
                     "captureSha256":expected_sha,"traceIntervalSha256":hashlib.sha256(raw).hexdigest(),
                     "captionRect":box,"ink":ink,"logical":logical,"lines":int(lines_count[1])}
    if not proof:return failed("no actual scalar caption proven")
    # Do not silently relax unrelated selection, title, subtitle, pane or
    # retained-label failures. Replace only the old AX-child-dependent result
    # for a unique verified scalar owner.
    for name,w in proof.items():
        issue="missing, duplicate, clipped action or complete caption: "+name
        if result["issues"].count(issue)!=1:return failed("original failure identity changed")
        result["issues"].remove(issue)
        result["commands"][name].update(qualified=True,nativeScalarWitness=w)
    result["qualified"]=not result["issues"]
    result["scalarSnapshotProof"]={"qualified":result["qualified"],"nativeReceipt":rid,"nativeScrollBaseline":scroll_signature,"traceRange":[begin,end],
                                   "captureSha256":expected_sha,"commandCount":len(proof),
                                   "rawTraceIntervalSha256":hashlib.sha256(raw).hexdigest(),
                                   "note":"Actual preclip Pango ink/logical extents; not screenshot glyph recognition or visual acceptance."}
    return result

def native_scroll_state(nodes,pane,selected,sentinel,frame_name="Wawona"):
    if not pane or not fully_contained(nodes,pane,frame_name) or not selected or not fully_contained(nodes,selected,frame_name):
        raise RuntimeError("scroll owner or selected row not fully contained")
    sidebar=common_scroll(nodes,[selected],(pane,))
    if not sidebar or not fully_contained(nodes,sidebar,frame_name):
        raise RuntimeError("missing exclusive sidebar scroll owner")
    rows=[n for n in nodes if n["role"]=="push button" and descendant(n,sidebar)]
    if not rows:raise RuntimeError("no sidebar row offset witnesses")
    matches=[n for n in nodes if n["name"]==sentinel and n["role"]=="label" and descendant(n,pane)]
    if len(matches)!=1 or not valid_rect(matches[0]["window"]):raise RuntimeError("missing, duplicate, or zero-size bottom sentinel")
    bottom=matches[0]
    if not contains([pane["window"][0],bottom["window"][1],pane["window"][2],bottom["window"][3]],bottom["window"]):
        raise RuntimeError("bottom sentinel clipped horizontally")
    return {"pane":pane["window"],"selected":selected["window"],"sidebar":sidebar["window"],
            "sidebarRows":[(n["name"],n["window"],n["visible"],n["showing"]) for n in rows],
            "bottom":bottom["window"],"bottomContained":fully_contained(nodes,bottom,frame_name)}

def scroll_transition(top,bottom,back,requires_motion):
    stable=lambda a,b:all(a[k]==b[k] for k in ("pane","selected","sidebar","sidebarRows"))
    return bool(stable(top,bottom) and stable(top,back) and bottom["bottomContained"]
                and back["bottom"]==top["bottom"]
                and ((bottom["bottom"][1]<top["bottom"][1]) if requires_motion else bottom["bottom"]==top["bottom"]))

def observe(api):
    out=api["OUT"]
    reference=api["MODE"]=="gtk-layout-reference"
    fixture=api["MODE"]=="fixture-layout-ui-observer"
    ui_only=api["MODE"]=="product-layout-ui-observer" or fixture
    strict_reflow=ui_only and api["os"].environ.get("WWN_NATIVE_REFLOW_DIAGNOSTIC")=="1"
    scroll_ledger=[]
    window_name="GTK stock reference" if reference else "Flex Scroll Geometry" if fixture else "Wawona"
    receipt=api["RECEIPT"]
    resize=runpy.run_path(str(Path(__file__).with_name("native-window-resize.py")))
    shot,locate,vertical,mouse,pixels=(resize[k] for k in ("shot","locate","vertical_bounds","mouse","pixels"))
    sp=api["pyatspi"]
    outer=api["sys"].argv[3]
    click,wait,button,name=(api[k] for k in ("click","wait","button","name"))
    bounds=json.loads((out/"native-window-geometry.json").read_text())["after"]
    ledger=[]
    receipt["layoutObservations"]=ledger
    receipt["observerOnly"]=True
    receipt["grantAttempted"]=False
    receipt["uiOnly"]=ui_only
    receipt["referenceOnly"]=reference
    receipt["fixtureOnly"]=fixture
    receipt["transportObserverParked"]=ui_only or reference
    receipt["clientCheckpointPlan"]=[] if ui_only or reference else [{"index":i,"width":w,"status":"not observed"} for i,w in enumerate(WIDTHS)]
    receipt["configureAckVerified"]=False
    trace_only=ui_only and api["os"].environ.get("EXACT_GTK_LAYOUT_TRACE")=="1"
    receipt["configureAckEvidence"]=("UI-only GTK geometry trace; protocol debug disabled to avoid interleaving. No configure/ack correlation."
                                     if trace_only else "Raw WAYLAND_DEBUG=client launch.log only; no serial-to-resize correlation asserted.")
    expected_pid=int(api["os"].environ["WWN_NATIVE_OBSERVER_APP_PID"])
    def ext(obj,coord):
        try:
            r=obj.queryComponent().getExtents(coord)
            return [r.x,r.y,r.width,r.height]
        except (RuntimeError,NotImplementedError,api["GLibError"]):
            return None
    def tree():
        desktop=sp.Registry.getDesktop(0)
        candidates=[]
        for ai in range(desktop.childCount):
            application=desktop.getChildAtIndex(ai)
            if application is None or application.getRoleName()!="application":continue
            for fi in range(application.childCount):
                frame=application.getChildAtIndex(fi)
                if frame is None:continue
                record=api["describe"](frame)
                if record["role"]=="frame" and record["name"]==window_name and api["visible"](record):
                    candidates.append((application,frame,[ai,fi]))
        if len(candidates)!=1:raise RuntimeError("expected one showing named native frame")
        application,frame,path=candidates[0]
        if application.get_process_id()!=expected_pid or frame.get_process_id()!=expected_pid:
            raise RuntimeError("native accessibility frame does not belong to launched process")
        stack=[(frame,path)]
        nodes=[]
        while stack:
            obj,path=stack.pop()
            if len(nodes)>=3000 or obj is None: raise RuntimeError("incomplete AT-SPI tree")
            record=api["describe"](obj)
            state=obj.getState()
            record.update(path=path,window=ext(obj,sp.WINDOW_COORDS),screen=ext(obj,sp.DESKTOP_COORDS),
                selected=state.contains(sp.STATE_SELECTED),focused=state.contains(sp.STATE_FOCUSED),
                checked=state.contains(sp.STATE_CHECKED),expanded=state.contains(sp.STATE_EXPANDED))
            nodes.append(record)
            count=obj.childCount
            if count>1000:raise RuntimeError("unbounded AT-SPI children")
            for i in reversed(range(count)):
                stack.append((obj.getChildAtIndex(i),path+[i]))
        return nodes
    def stable_signature(nodes):
        return [tuple(r[k] for k in ("path","name","role","window","selected","checked","focused","expanded",
                                     "enabled","description","visible","showing")) for r in nodes]
    def route_state(nodes,route,target):
        showing=[r for r in nodes if api["visible"](r)]
        def rows(pred):
            return [r for r in showing if pred(r)]
        def one(pred,label):
            matches=rows(pred)
            if len(matches)!=1:raise RuntimeError("missing or ambiguous current "+label)
            return matches[0]
        def same(label,role):
            return lambda r:r["name"]==label and r["role"]==role
        def named_button(*labels):
            return lambda r:r["name"] in labels and r["role"] in ("push button","toggle button","button")
        if reference:
            measured=json.loads((out/"reference-current.json").read_text())
            if measured["referenceOnly"] is not True or measured["pid"]!=expected_pid:
                raise RuntimeError("reference measurement does not belong to mounted stock GTK process")
            if abs(measured["windowSize"][0]-target)>16:
                raise RuntimeError("stock GTK allocation did not settle to requested width")
            if measured["route"]!=route or measured["selection"]!=("Desktop Linux" if route=="machines" else "Display"):
                raise RuntimeError("reference route/selection mismatch")
            needed={"sidebar","detail","selectedRow","title","search","primaryAction","sortFilter"} if route=="machines" else {"sidebar","detail","selectedRow","title","settingControl"}
            if not needed.issubset(measured["widgets"]) or any(min(measured["widgets"][k][2:])<=0 for k in needed):
                raise RuntimeError("incomplete mounted reference geometry")
            return {"presentation":"stock-gtk-reference","measured":measured}
        if fixture and route=="fixture-reflow":
            chosen=one(named_button(STRESS["row"]),"long fixture selected native row")
            actions=rows(named_button(STRESS["buttons"][0][0]))
            pane=common_scroll(nodes,actions,(chosen,)) if len(actions)==1 else None
            witness=strict_header_witness(nodes,chosen,pane,STRESS,window_name)
            width_ok=bool(pane and valid_rect(pane["window"]) and pane["window"][0]==272 and pane["window"][2]==target-272)
            return {"presentation":"generic-long-native-flex-scroll","selectedFixtureRow":chosen,"detailPane":pane,
                    "detail":witness["title"],"detailWitness":{"geometryQualified":witness["qualified"] and width_ok,
                    "titleQualified":bool(witness["title"]),"headerWitness":witness,"detailWidthQualified":width_ok}}
        if fixture:
            chosen=one(named_button("Beta"),"fixture Beta sidebar row")
            actions=rows(named_button("Inspect"));action=actions[0] if len(actions)==1 else None
            pane=common_scroll(nodes,[action],(chosen,)) if action else None
            headings=rows(lambda r:r["name"]=="Beta" and r["role"]=="heading" and pane and descendant(r,pane))
            title=headings[0] if len(headings)==1 else None
            title_ok=bool(pane and title and fully_contained(nodes,title,window_name))
            action_ok=bool(pane and action and fully_contained(nodes,action,window_name))
            width_ok=bool(pane and valid_rect(pane["window"]) and pane["window"][0]==272 and pane["window"][2]==target-272)
            body_ok=bool(pane and fully_contained(nodes,pane,window_name))
            return {"presentation":"generic-native-flex-scroll","selectedFixtureRow":chosen,"detailPane":pane,"detail":title,"action":action,
                    "detailWitness":{"titleQualified":title_ok,"actionQualified":action_ok,"detailWidthQualified":width_ok,
                                     "expectedDetailWidth":target-272,"bodyContainedInNativeFrame":body_ok,"geometryQualified":title_ok and action_ok and width_ok and body_ok}}
        # The frozen Contract actually declares Linux isDesktop and isWide;
        # nevertheless observe a possible narrow native compact projection as
        # a distinct diagnostic outcome, never demand both route presentations.
        if route in ("machines","machines-secondary"):
            profile=PROFILES["Lab box" if route=="machines-secondary" else "Desktop Linux"] if strict_reflow else None
            selected=lambda r:r["role"]=="push button" and (r["name"]==profile["row"] if profile else r["name"].startswith("Desktop Linux,")) and "Current item" in r["description"]
            search=lambda r:r["name"]=="Search machines" and r["role"] in ("entry","text")
            if rows(selected) or rows(search):
                current=one(selected,"selected exact machine row");entry=one(search,"Machines search")
                witness=detail_witness(nodes,"machines",current,entry,profile)
                return {"presentation":"wide-split","desktopWideContractMatchesObserved":True,
                        "currentMachine":current,"search":entry,"detail":witness["title"],
                        "detailPane":witness["pane"],"detailWitness":witness}
            if target!=540:raise RuntimeError("wide Machines lost selected sidebar/detail")
            return {"presentation":"compact-detail","desktopWideContractMatchesObserved":False,
                    "detail":one(same("Desktop Linux","heading"),"compact Desktop Linux detail heading"),
                    "back":one(named_button("Back to Machines","Machines","Back"),"compact Machines back"),
                    "edit":one(named_button("Edit machine","Edit","Edit…"),"compact machine edit")}
        if route=="settings":
            nav=same("Display","push button")
            if rows(nav):
                current=one(nav,"Display navigation row");witness=detail_witness(nodes,route,current)
                return {"presentation":"wide-split","desktopWideContractMatchesObserved":True,
                        "section":witness["title"],"sectionRow":current,"setting":witness["setting"],
                        "detailPane":witness["pane"],"detailWitness":witness}
            if target!=540:raise RuntimeError("wide Settings lost Display sidebar")
            return {"presentation":"compact-section","desktopWideContractMatchesObserved":False,
                    "section":one(same("Display","heading"),"compact Display detail heading"),
                    "setting":one(same("Force Server-Side Decorations","check box"),"compact Display decoration control"),
                    "back":one(named_button("Back to Settings","Settings","Back"),"compact Settings back")}
        return {"session":one(same("Desktop Linux","heading"),"Desktop Linux session heading"),
                "sessionTab":one(same("Desktop Linux","page tab"),"Desktop Linux client tab"),
                "readOnly":one(same("Live Wayland CPU frame stream · read-only","label"),"read-only status"),
                "image":one(same("Wayland frame stream, read-only","image"),"live frame")}
    def geometry(p,target):
        b=locate(p,target)
        b.update(vertical(p,b))
        if fixture:
            return fixture_frame_geometry(tree(),b,target)
        if abs(b["width"]-target)>8 or abs(b["height"]-900)>8:
            raise RuntimeError(f"unexpected actual frame dimensions {b}")
        return b
    def resize_to(target,label):
        nonlocal bounds
        old=bounds.copy()
        start_ns=time.monotonic_ns()
        start_log=(out/"launch.log").stat().st_size
        dx=target-bounds["width"]
        if abs(dx)>2:
            x=bounds["right"]-30;y=bounds["frameTop"]+200
            mouse("windowfocus",outer)
            if x+dx>=bounds["screenWidth"]-10:
                mouse("mousemove",bounds["left"]+150,bounds["frameTop"]+80,"keydown","Super_L","mousedown",1,"sleep",.2,"mousemove",180,bounds["frameTop"]+80,"sleep",.2,"mouseup",1,"keyup","Super_L")
                time.sleep(.6)
                p=out/(label+"-moved.png");shot(p)
                bounds=geometry(p,old["width"]);x=bounds["right"]-30;y=bounds["frameTop"]+200
                dx=target-bounds["width"]
            mouse("mousemove",x,y,"keydown","Super_L","mousedown",3,"sleep",.2,"mousemove",x+dx,y,"sleep",.3,"mouseup",3,"keyup","Super_L")
        p=out/(label+"-resize.png")
        time.sleep(1);shot(p);bounds=geometry(p,target)
        ledger.append({"event":"native Weston resize","requestedWidth":target,"before":old,"after":bounds,
                       "startMonotonicNs":start_ns,"finishMonotonicNs":time.monotonic_ns(),
                       "waylandLogByteRange":[start_log,(out/"launch.log").stat().st_size],
                       "configureAckVerified":False,"logKind":"GTK geometry" if trace_only else "Wayland debug",
                       "note":"Actual resize; not a serial-verified configure/ack."})
        (out/"layout-ledger.json").write_text(json.dumps(ledger,indent=2)+"\n")
    def live_screen():
        fields=subprocess.check_output(["xdotool","getdisplaygeometry"],text=True,timeout=10).split()
        if len(fields)!=2 or any(not q.isdecimal() for q in fields):
            raise RuntimeError("missing actual Xvfb root screen dimensions")
        w,h=map(int,fields)
        if w<=0 or h<=0 or w>8192 or h>8192:raise RuntimeError("invalid actual Xvfb root dimensions")
        return w,h
    def fresh_fixture_shot(final,attempt,capture_id,nodes):
        temp=final.with_name(f"{final.stem}-attempt-{attempt}.png")
        info=capture_native_fixture(shot,temp,capture_id,out/"launch.log",nodes)
        return temp,info
    def complete_fixture_shot(temp,final,info,nodes):
        if final.exists() or final.is_symlink():raise RuntimeError("fixture capture already exists")
        temp.rename(final)
        info.update(file=final.name,afterTreeSha256=stable_tree_hash(nodes))
        return info
    def sample(route,index,target):
        label=f"{route}-{index}-{target}"
        checkpoint=receipt["clientCheckpointPlan"][index] if route=="client" else None
        if checkpoint is not None:checkpoint["status"]="failed or incomplete"
        resize_to(target,label)
        p=out/(label+".png")
        # Bracket the screenshot with equal showing-node signatures and verified
        # native extents; do not infer geometry from a stale accessible object.
        last_error="tree changed during capture"
        capture_meta=None;scalar_fixture=fixture and route=="fixture-reflow" and trace_only
        for attempt in range(5):
            try:
                a=tree();before_route=route_state(a,route,target)
                if scalar_fixture:
                    capture_id=f"{label}-attempt-{attempt}"
                    temp,info=fresh_fixture_shot(p,attempt,capture_id,a)
                else:shot(p)
                b=tree();after_route=route_state(b,route,target)
                if stable_signature(a)==stable_signature(b) and before_route==after_route:
                    if scalar_fixture:capture_meta=complete_fixture_shot(temp,p,info,b)
                    break
            except (RuntimeError,api["GLibError"]) as error:
                last_error=str(error)
            time.sleep(.2)
        else:
            if checkpoint is not None:checkpoint["reason"]=last_error
            raise RuntimeError("unstable or invalid Wawona route during "+label+": "+last_error)
        actual=geometry(p,target)
        (out/(label+"-atspi.json")).write_text(json.dumps(b,indent=2)+"\n")
        record={"event":"stable native reflow layout" if route in ("fixture-reflow","machines-secondary") else "stable native layout","route":route,"width":target,"frame":actual,
          "captureSha256":hashlib.sha256(p.read_bytes()).hexdigest(),"stableAttempts":attempt+1,
          "observedAppPid":expected_pid,"rootFrame":b[0],"verifiedRouteState":after_route,
          "traceLogByteRange":[ledger[-1]["waylandLogByteRange"][0],(out/"launch.log").stat().st_size],
          "coordinateSpace":"WINDOW_COORDS relative to GTK frame; DESKTOP_COORDS (screen-relative) recorded as reported, not assumed global on Wayland",
          "showingRectangles":sum(api["visible"](r) and r["window"] is not None for r in b)}
        if fixture and route=="fixture-reflow" and trace_only:
            witness=after_route["detailWitness"]
            h=witness["headerWitness"]
            screen=live_screen()
            record["nativeCapture"]=capture_meta;record["actualScreenDimensions"]=screen
            actual_scalar=qualify_fixture_scalar_header(h,b,after_route["detailPane"],p,record["captureSha256"],
                out/"launch.log",*record["traceLogByteRange"],target,capture_meta,capture_id,screen,pixels)
            witness["headerWitness"]=actual_scalar
            witness["geometryQualified"]=actual_scalar["qualified"] and witness["detailWidthQualified"]
        if route=="client":
            images=[r for r in b if api["visible"](r) and r["role"]=="image" and r["name"]=="Wayland frame stream, read-only"]
            if len(images)!=1 or not images[0]["window"]:
                record.update(causalQuadrantsMatch=False,containedInNativeWindow=False,clientCheckpointPassed=False,
                               reason="missing actual frame allocation")
                checkpoint["status"]="failed"
                checkpoint["reason"]=record["reason"]
                ledger.append(record)
                (out/"layout-ledger.json").write_text(json.dumps(ledger,indent=2)+"\n")
                return
            rx,ry,rw,rh=images[0]["window"]
            scale=min(rw/96,rh/64);w,h=round(96*scale),round(64*scale)
            x=actual["left"]+rx+(rw-w)//2;y=actual["frameTop"]+ry+(rh-h)//2
            sw,sh,raw=pixels(p)
            guard=w>=300 and h>=200 and x>=0 and y>=0 and x+w<=sw and y+h<=sh
            contained=x>=actual["left"] and y>=actual["frameTop"] and x+w<=actual["right"] and y+h<=actual["frameBottom"]
            expected=[[255,0,0],[0,255,0],[0,0,255],[255,255,255]]
            colors=[]
            if w>16 and h>16 and contained and x>=0 and y>=0 and x+w<=sw and y+h<=sh:
                for u,v in ((.25,.25),(.75,.25),(.25,.75),(.75,.75)):
                    px,py=int(x+w*u),int(y+h*v)
                    vals=[raw[((py+dy)*sw+px+dx)*3:((py+dy)*sw+px+dx)*3+3] for dy in (-2,0,2) for dx in (-2,0,2)]
                    colors.append([round(sum(q[c] for q in vals)/len(vals)) for c in range(3)])
            matches=len(colors)==4 and all(max(abs(a-b) for a,b in zip(c,e))<=12 for c,e in zip(colors,expected))
            record.update(pictureWindow=images[0]["window"],fittedScreen=[x,y,w,h],originalPointerGuard=guard,
               containedInNativeWindow=contained,viewportHeightFraction=h/actual["height"],
               originalTallDensityGate=h/actual["height"]>=.65,quadrants=colors,causalQuadrantsMatch=matches,
               clientCheckpointPassed=contained and matches and (target!=1280 or (guard and h/actual["height"]>=.65)))
            checkpoint["status"]="passed" if record["clientCheckpointPassed"] else "failed"
        ledger.append(record)
        (out/"layout-ledger.json").write_text(json.dumps(ledger,indent=2)+"\n")
    def verify_reflow_scroll(route,index,target,profile):
        """Actual bounded native scrolling of the detail, not the outer shell."""
        label=f"{route}-{index}-{target}-detail-scroll"
        def snapshot(phase=None):
            p=out/f"{label}-{phase}.png" if phase else None
            meta=None;fresh=bool(p and fixture and route=="fixture-reflow" and trace_only)
            for attempt in range(5):
                a=tree()
                if fresh:
                    capture_id=f"{label}-{phase}-attempt-{attempt}"
                    temp,info=fresh_fixture_shot(p,attempt,capture_id,a)
                elif p:shot(p)
                b=tree()
                if stable_signature(a)==stable_signature(b):
                    if fresh:meta=complete_fixture_shot(temp,p,info,b)
                    break
                time.sleep(.2)
            else:raise RuntimeError("scroll AX snapshot did not stabilize")
            selected_matches=[n for n in b if n["name"]==profile["row"] and n["role"]=="push button"]
            if len(selected_matches)!=1:raise RuntimeError("actual selected machine row missing or duplicate")
            selected=selected_matches[0]
            if not fixture and "Current item" not in selected["description"]:raise RuntimeError("actual selected machine identity lost during scroll")
            sent=[n for n in b if n["name"]==profile["bottom"] and n["role"]=="label"]
            if len(sent)!=1:raise RuntimeError("bottom sentinel missing or ambiguous")
            pane=common_scroll(b,[sent[0]],(selected,))
            st=native_scroll_state(b,pane,selected,profile["bottom"],window_name)
            if p:
                (out/f"{label}-{phase}-atspi.json").write_text(json.dumps(b,indent=2)+"\n")
                st.update(captureSha256=hashlib.sha256(p.read_bytes()).hexdigest(),capture=p.name)
                if fresh:st.update(nativeCapture=meta,captureAttempt=attempt,actualScreenDimensions=live_screen())
            return st
        top=snapshot("top")
        scroll_trace_begin=(out/"launch.log").stat().st_size
        must_move=not top["bottomContained"]
        px,py,w,h=top["pane"]
        x=int(bounds["left"]+px+w/2);y=int(bounds["frameTop"]+py+h/2)
        mouse("mousemove",x,y)
        bottom=None;back=None;errors=[];steps=[]
        try:
            for i in range(16):
                mouse("click","--repeat",4,5);time.sleep(.22)
                now=snapshot();steps.append({"direction":"down","index":i,"sentinel":now["bottom"],"sidebarUnchanged":now["sidebarRows"]==top["sidebarRows"]})
                if now["bottomContained"]:
                    mouse("click","--repeat",2,5);time.sleep(.25);final=snapshot("bottom")
                    if now["bottom"]==final["bottom"]:
                        bottom=final;break
            if not bottom:raise RuntimeError("actual bottom sentinel not reached/stable")
        except (RuntimeError,api["GLibError"]) as exc:
            errors.append(str(exc))
        finally:
            for i in range(16):
                mouse("click","--repeat",4,4);time.sleep(.22)
                now=snapshot();steps.append({"direction":"up","index":i,"sentinel":now["bottom"],"sidebarUnchanged":now["sidebarRows"]==top["sidebarRows"]})
                if now["bottom"]==top["bottom"]:
                    back=snapshot("back");break
            if not back:errors.append("scroll did not restore initial detail offset")
        qualified=bool(not errors and top and bottom and back and scroll_transition(top,bottom,back,must_move))
        header=route_state(tree(),route,target) if back else {}
        if back and fixture and route=="fixture-reflow" and trace_only:
            back_nodes=json.loads((out/f"{label}-back-atspi.json").read_text())
            if stable_signature(back_nodes)!=stable_signature(tree()):
                raise RuntimeError("restored fixture AX changed after actual back capture")
            header=route_state(back_nodes,route,target)
            witness=header["detailWitness"]
            sample_record=ledger[-1]
            if sample_record.get("route")!=route or sample_record.get("width")!=target:
                raise RuntimeError("missing prior independently qualified fixture capture")
            baseline=sample_record["verifiedRouteState"]["detailWitness"]["headerWitness"]
            # The fresh root screenshot must also locate the actual restored
            # native window through the original Weston pixel geometry path.
            back["frame"]=geometry(out/back["capture"],target)
            if (back["frame"]["screenWidth"],back["frame"]["screenHeight"])!=tuple(back["actualScreenDimensions"]):
                raise RuntimeError("restored fixture screenshot screen/window geometry mismatch")
            actual_scalar=qualify_fixture_scalar_header(witness["headerWitness"],back_nodes,header["detailPane"],
                out/back["capture"],back["captureSha256"],out/"launch.log",scroll_trace_begin,
                (out/"launch.log").stat().st_size,target,back["nativeCapture"],
                f"{label}-back-attempt-{back['captureAttempt']}",tuple(back["actualScreenDimensions"]),pixels,baseline)
            witness["headerWitness"]=actual_scalar
            witness["geometryQualified"]=actual_scalar["qualified"] and witness["detailWidthQualified"]
        qualified=qualified and header.get("detailWitness",{}).get("geometryQualified",False) and all(x["sidebarUnchanged"] for x in steps)
        record={"route":route,"index":index,"width":target,"selectedIdentity":profile["row"],"requiresMotion":must_move,
                "top":top,"bottom":bottom,"back":back,"restoredHeader":header,"steps":steps,"errors":errors,"qualified":qualified}
        scroll_ledger.append(record)
        (out/"reflow-scroll-ledger.json").write_text(json.dumps(scroll_ledger,indent=2)+"\n")
        if not back:raise RuntimeError("could not restore prior native scroll state; remaining captures unsafe")

    # Select once on an actual wide route, then observe both directions without
    # reselecting. Transition between route families at 900 only, so legacy
    # compact detail navigation cannot conflict with the existing connector.
    if fixture:
        bounds=fixture_frame_geometry(tree(),bounds,540)
        resize_to(900,"setup-fixture-wide")
        click(button(name("Beta")),"fixture-select-beta")
        for i,w in enumerate(WIDTHS):sample("fixture",i,w)
        rows=[r for r in ledger if r.get("route")=="fixture"]
        receipt["fixtureGeometryQualified"]=len(rows)==len(WIDTHS) and all(r["verifiedRouteState"]["detailWitness"]["geometryQualified"] for r in rows)
        if not receipt["fixtureGeometryQualified"]:raise RuntimeError("generic native fixture detail geometry failed; raw observations retained")
        if strict_reflow:
            resize_to(900,"fixture-prepare-long-labels")
            click(button(name("Long labels")),"fixture-select-long-labels")
            for i,w in enumerate(WIDTHS):
                sample("fixture-reflow",i,w)
                verify_reflow_scroll("fixture-reflow",i,w,STRESS)
            extra=[r for r in ledger if r.get("event")=="stable native reflow layout"]
            receipt["longFixtureQualified"]=len(extra)==len(WIDTHS) and all(r["verifiedRouteState"]["detailWitness"]["geometryQualified"] for r in extra) and len(scroll_ledger)==len(WIDTHS) and all(r["qualified"] and r["requiresMotion"] for r in scroll_ledger)
            if not receipt["longFixtureQualified"]:raise RuntimeError("long native fixture geometry or actual motion failed")
        return
    resize_to(900,"setup-machines-wide")
    wait(button(name("Settings")),"observer-settings")
    if not reference:
        wait(name("Search machines"),"observer-machines")
        click(button(lambda r:r["name"].startswith("Desktop Linux,")),"observer-machine")
        wait(lambda r:r["name"].startswith("Desktop Linux,") and "Current item" in r["description"],"observer-machine-selected")
    for i,w in enumerate(WIDTHS):
        sample("machines",i,w)
        if strict_reflow:verify_reflow_scroll("machines",i,w,PROFILES["Desktop Linux"])
    resize_to(900,"restore-machines-wide-before-settings")
    receipt["machinesSelectionRestoredBeforeSettings"]=route_state(tree(),"machines",900)
    if strict_reflow:
        click(button(lambda r:r["name"]==PROFILES["Lab box"]["row"]),"observer-second-machine")
        wait(lambda r:r["name"]==PROFILES["Lab box"]["row"] and "Current item" in r["description"],"observer-second-selected")
        for i,w in enumerate(WIDTHS):
            sample("machines-secondary",i,w)
            verify_reflow_scroll("machines-secondary",i,w,PROFILES["Lab box"])
        resize_to(900,"restore-secondary-before-settings")
        click(button(lambda r:r["name"]==PROFILES["Desktop Linux"]["row"]),"observer-reselect-original")
        wait(lambda r:r["name"]==PROFILES["Desktop Linux"]["row"] and "Current item" in r["description"],"observer-original-restored")
    click(button(name("Settings")),"observer-settings-open")
    if not reference:
        click(button(name("Display")),"observer-display")
        wait(lambda r:"Force Server-Side Decorations" in r["name"],"observer-display-fields")
    for i,w in enumerate(WIDTHS):sample("settings",i,w)
    resize_to(900,"restore-settings-wide-before-client")
    receipt["settingsSelectionRestoredBeforeClient"]=route_state(tree(),"settings",900)
    if reference:
        receipt["referenceOnly"]=True
        receipt["referenceGeometryComplete"]=True
        return
    click(button(lambda r:r["name"] in ("Done","Close Settings")),"observer-setting-close")
    wait(name("Search machines"),"observer-return-machines")
    if ui_only:
        receipt["uiOnly"]=True
        receipt["machinesSelectionRestoredAfterSettings"]=route_state(tree(),"machines",900)
        receipt["nativeLayoutEvidenceComplete"]=True
        receipt["desktopWideContractMatchesObserved"]=all(r["verifiedRouteState"].get("desktopWideContractMatchesObserved",True) for r in ledger if r.get("route") in ("machines","settings"))
        ui_rows=[r for r in ledger if r.get("event")=="stable native layout" and r.get("route") in ("machines","settings")]
        receipt["allDetailGeometryQualified"]=len(ui_rows)==2*len(WIDTHS) and all(r["verifiedRouteState"].get("detailWitness",{}).get("geometryQualified",False) for r in ui_rows)
        if strict_reflow:
            extra=[r for r in ledger if r.get("event")=="stable native reflow layout"]
            receipt["secondaryGeometryQualified"]=len(extra)==len(WIDTHS) and all(r["verifiedRouteState"]["detailWitness"]["geometryQualified"] for r in extra)
            receipt["allNativeScrollQualified"]=len(scroll_ledger)==2*len(WIDTHS) and all(r["qualified"] for r in scroll_ledger)
            receipt["selectionRestoredAfterSettingsQualified"]=receipt["machinesSelectionRestoredAfterSettings"]["detailWitness"]["geometryQualified"]
            if not all(receipt[k] for k in ("secondaryGeometryQualified","allNativeScrollQualified","selectionRestoredAfterSettingsQualified")):
                raise RuntimeError("secondary native geometry, scrolling or selection restoration failed")
        if not receipt["desktopWideContractMatchesObserved"] or not receipt["allDetailGeometryQualified"]:
            raise RuntimeError("desktop presentation or detail title/action containment failed; all raw captures retained")
        return
    endpoint,_=api["connect_product_bridge"]()
    for i,w in enumerate(WIDTHS):sample("client",i,w)
    api["close_product_bridge"](endpoint,"observer-session-closed")
    log=Path(api["os"].environ["WWN_NATIVE_POINTER_CLIENT_LOG"]).read_text()
    receipt["clientPresses"]=log.count("actual wl_pointer press count=")
    receipt["clientReleases"]=log.count("actual wl_pointer release count=")
    if receipt["clientPresses"] or receipt["clientReleases"]:raise RuntimeError("observer leaked pointer input")
    rows=[r for r in ledger if r.get("route")=="client"]
    receipt["allClientCheckpointsQualified"]=len(rows)==len(WIDTHS) and all(r["clientCheckpointPassed"] for r in rows)
    wide=[r for r in rows if r["width"]==1280]
    receipt["wideClientGeometryQualified"]=len(wide)==1 and all(wide[0].get(k,False) for k in ("originalPointerGuard","containedInNativeWindow","originalTallDensityGate","causalQuadrantsMatch"))
    receipt["desktopWideContractMatchesObserved"]=all(r["verifiedRouteState"].get("desktopWideContractMatchesObserved",True) for r in ledger if r.get("route") in ("machines","settings"))
    if not receipt["allClientCheckpointsQualified"] or not receipt["wideClientGeometryQualified"] or not receipt["desktopWideContractMatchesObserved"]:
        raise RuntimeError("actual client geometry/pixel or desktop presentation checkpoint failed; no grant attempted")
