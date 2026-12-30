"""Observer-only native GTK geometry checkpoint. No pointer grant or client click."""
import json
import math
import hashlib
from pathlib import Path
import runpy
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

def detail_witness(nodes,route,selected,search=None):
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
        headings=[r for r in visible if r["name"]=="Desktop Linux" and r["role"]=="heading" and pane and descendant(r,pane) and (not selected or not descendant(r,selected))]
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
    return {"pane":pane,"title":title,"titleQualified":title_ok,"setting":setting,
            "settingQualified":route=="settings" and fully_contained(nodes,setting),
            "geometryIssues":issues,"geometryQualified":not issues}

def observe(api):
    out=api["OUT"]
    reference=api["MODE"]=="gtk-layout-reference"
    fixture=api["MODE"]=="fixture-layout-ui-observer"
    ui_only=api["MODE"]=="product-layout-ui-observer" or fixture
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
        if route=="machines":
            selected=lambda r:r["role"]=="push button" and r["name"].startswith("Desktop Linux,") and "Current item" in r["description"]
            search=lambda r:r["name"]=="Search machines" and r["role"] in ("entry","text")
            if rows(selected) or rows(search):
                current=one(selected,"selected Desktop Linux row");entry=one(search,"Machines search")
                witness=detail_witness(nodes,route,current,entry)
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
    def sample(route,index,target):
        label=f"{route}-{index}-{target}"
        checkpoint=receipt["clientCheckpointPlan"][index] if route=="client" else None
        if checkpoint is not None:checkpoint["status"]="failed or incomplete"
        resize_to(target,label)
        p=out/(label+".png")
        # Bracket the screenshot with equal showing-node signatures and verified
        # native extents; do not infer geometry from a stale accessible object.
        last_error="tree changed during capture"
        for attempt in range(5):
            try:
                a=tree();before_route=route_state(a,route,target);shot(p);b=tree();after_route=route_state(b,route,target)
                if stable_signature(a)==stable_signature(b) and before_route==after_route:break
            except (RuntimeError,api["GLibError"]) as error:
                last_error=str(error)
            time.sleep(.2)
        else:
            if checkpoint is not None:checkpoint["reason"]=last_error
            raise RuntimeError("unstable or invalid Wawona route during "+label+": "+last_error)
        actual=geometry(p,target)
        (out/(label+"-atspi.json")).write_text(json.dumps(b,indent=2)+"\n")
        record={"event":"stable native layout","route":route,"width":target,"frame":actual,
          "captureSha256":hashlib.sha256(p.read_bytes()).hexdigest(),"stableAttempts":attempt+1,
          "observedAppPid":expected_pid,"rootFrame":b[0],"verifiedRouteState":after_route,
          "traceLogByteRange":[ledger[-1]["waylandLogByteRange"][0],(out/"launch.log").stat().st_size],
          "coordinateSpace":"WINDOW_COORDS relative to GTK frame; DESKTOP_COORDS (screen-relative) recorded as reported, not assumed global on Wayland",
          "showingRectangles":sum(api["visible"](r) and r["window"] is not None for r in b)}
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
        return
    resize_to(900,"setup-machines-wide")
    wait(button(name("Settings")),"observer-settings")
    if not reference:
        wait(name("Search machines"),"observer-machines")
        click(button(lambda r:r["name"].startswith("Desktop Linux,")),"observer-machine")
        wait(lambda r:r["name"].startswith("Desktop Linux,") and "Current item" in r["description"],"observer-machine-selected")
    for i,w in enumerate(WIDTHS):sample("machines",i,w)
    resize_to(900,"restore-machines-wide-before-settings")
    receipt["machinesSelectionRestoredBeforeSettings"]=route_state(tree(),"machines",900)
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
        ui_rows=[r for r in ledger if r.get("route") in ("machines","settings")]
        receipt["allDetailGeometryQualified"]=len(ui_rows)==2*len(WIDTHS) and all(r["verifiedRouteState"].get("detailWitness",{}).get("geometryQualified",False) for r in ui_rows)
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
