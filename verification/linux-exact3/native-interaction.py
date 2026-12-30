#!/usr/bin/python3
"""Actual native GTK AT-SPI and keyboard proof inside the private Weston lane.

Record the actual accessible tree and real actions; no simulated DOM, OCR-only
assertion, profile persistence write, or remote connection.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import sys
import time

import pyatspi

OUT = Path(sys.argv[1])
MODE = sys.argv[2]
OUT.mkdir(parents=True, exist_ok=True)
RECEIPT = {"mode": MODE, "steps": []}


def describe(obj):
    state = obj.getState()
    return {
        "name": obj.name or "",
        "role": obj.getRoleName(),
        "description": obj.description or "",
        "visible": state.contains(pyatspi.STATE_VISIBLE),
        "showing": state.contains(pyatspi.STATE_SHOWING),
        "enabled": state.contains(pyatspi.STATE_ENABLED),
    }


def walk_once():
    root = pyatspi.Registry.getDesktop(0)
    stack = [root]
    found = []
    stale = False
    while stack and len(found) < 3000:
        obj = stack.pop()
        if obj is None:
            stale = True
            continue
        try:
            record = describe(obj)
            found.append((obj, record))
            for index in reversed(range(min(obj.childCount, 1000))):
                try:
                    child = obj.getChildAtIndex(index)
                    if child is None:
                        stale = True
                    else:
                        stack.append(child)
                except (RuntimeError, GLibError):
                    stale = True
        except (RuntimeError, GLibError):
            stale = True
    return found, stale


def walk():
    # GTK route replacement can retire a child after childCount but before
    # getChildAtIndex. Re-observe boundedly; never fabricate missing controls
    # or repeat an already-delivered native click.
    last = []
    for attempt in range(3):
        last, stale = walk_once()
        if not stale:
            return last
        RECEIPT["staleObservationRetries"] = RECEIPT.get("staleObservationRetries", 0) + 1
        time.sleep(0.05 * (attempt + 1))
    return last


# GI calls can fail during actual route destruction. Re-observe the next
# scene rather than holding a stale accessible pointer.
try:
    from gi.repository import GLib
    GLibError = GLib.Error
except ImportError:
    GLibError = RuntimeError


def visible(record):
    return record["visible"] and record["showing"]


def wait(predicate, label, seconds=15):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        nodes = walk()
        for obj, record in nodes:
            if visible(record) and predicate(record):
                return obj, record
        time.sleep(0.2)
    capture("failure-" + label)
    raise RuntimeError(f"actual visible accessible control missing: {label}")


def snapshot(name):
    observed = walk()
    _, records = zip(*observed) if observed else ((), ())
    (OUT / (name + "-atspi.json")).write_text(json.dumps(list(records), indent=2) + "\n")


def capture(name):
    snapshot(name)
    subprocess.run(["import", "-window", "root", str(OUT / (name + ".png"))], check=True)


def click(predicate, label):
    obj, record = wait(predicate, label)
    action = obj.queryAction()
    names = [action.getName(i) for i in range(action.nActions)]
    if not names:
        raise RuntimeError(f"{label} exposes no genuine native action")
    index = next((i for i, name in enumerate(names) if name.lower() in ("click", "activate", "press")), 0)
    if not action.doAction(index):
        raise RuntimeError(f"{label} native action refused")
    RECEIPT["steps"].append({"action": "AT-SPI", "control": record, "actualAction": names[index]})


def keyboard(*args):
    # The actual nested Weston window is observed via XQueryTree/xwininfo,
    # not guessed from an EWMH name (no X11 window manager on this runner).
    outer = sys.argv[3]
    subprocess.run(["xdotool", "windowfocus", outer], check=True)
    focus = subprocess.check_output(["xdotool", "getwindowfocus"], text=True).strip()
    if int(focus, 0) != int(outer, 0):
        raise RuntimeError(f"native outer X focus {focus} != {outer}")
    subprocess.run(["xdotool", *args], check=True)
    RECEIPT["steps"].append({"action": "X11 nested Weston native keyboard", "outerWindow": outer, "arguments": list(args)})


def editable_text(obj):
    # GTK 4.14.5 editable GetText clamps end to [0,len], so -1
    # unconditionally returns empty. Query the actual CharacterCount first.
    def read(candidate):
        text = candidate.queryText()
        count = text.characterCount
        value = text.getText(0, count)
        if len(value) != count:
            raise RuntimeError("native text count mismatch")
        return value
    try:
        return read(obj)
    except (NotImplementedError, RuntimeError, GLibError):
        for index in range(obj.childCount):
            try:
                child = obj.getChildAtIndex(index)
                if child is not None:
                    return read(child)
            except (NotImplementedError, RuntimeError, GLibError):
                pass
        raise RuntimeError("native search exposes no actual text interface")


def surface_origin(frame, bounds):
    # The width scan detects a flat full-width body row, not necessarily
    # GTK's titlebar origin. The actual titlebar is flat across an interior
    # strip; the Weston background is patterned. Confirm four contiguous
    # rows, rather than adding an assumed decoration height.
    import runpy
    pixels = runpy.run_path(str(Path(__file__).with_name("native-window-resize.py")))["pixels"]
    width, height, raw = pixels(frame)
    x, y = bounds["left"], bounds["top"]
    if width != bounds["screenWidth"] or height != bounds["screenHeight"]:
        raise RuntimeError("native focus frame geometry changed")
    flat = set()
    for row in range(max(40, y-85), min(height, y+8)):
        sample = raw[(row*width+x+24)*3:(row*width+x+144)*3]
        if len(sample) == 360 and all(max(sample[c::3])-min(sample[c::3]) <= 2 for c in range(3)):
            flat.add(row)
    candidates = [row for row in flat if all(row+i in flat for i in range(4))]
    if not candidates:
        raise RuntimeError("cannot observe actual GTK titlebar origin")
    return min(candidates)


def wait_search_value(expected):
    deadline = time.monotonic() + 5
    value = None
    while time.monotonic() < deadline:
        search, _ = wait(name("Search machines"), "search-value")
        value = editable_text(search)
        if value == expected:
            return value
        time.sleep(0.1)
    raise RuntimeError(f"actual native search value {value!r}, expected {expected!r}")


def name(expected):
    return lambda record: record["name"] == expected


def button(predicate):
    return lambda r: r["role"] in ("push button", "toggle button", "button") and predicate(r)


def focus_search(search):
    # First use the actual AT-SPI focus API. Some GTK SearchEntry delegate
    # objects expose text but refuse grabFocus; then send real pointer input,
    # derived from the measured actual native window and accessible bounds.
    try:
        if search.queryComponent().grabFocus():
            RECEIPT["steps"].append({"action": "native AT-SPI focus"})
            return
    except (RuntimeError, GLibError, NotImplementedError) as error:
        RECEIPT["steps"].append({"state": "AT-SPI focus refused", "reason": str(error)})
    bounds = json.loads((OUT / "native-window-geometry.json").read_text())["after"]
    frame = OUT / "product-search-focus-observation.png"
    subprocess.run(["import", "-window", "root", str(frame)], check=True)
    origin = surface_origin(frame, bounds)
    rect = search.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
    rx, ry, rw, rh = rect.x, rect.y, rect.width, rect.height
    if not (0 <= rx < bounds["width"] and 0 <= ry < 250 and rw > 40 and rh > 10):
        raise RuntimeError("actual native search extents invalid")
    x = bounds["left"] + rx + min(rw // 2, 80)
    y = origin + ry + rh // 2
    keyboard("mousemove", str(x), str(y), "click", "1")
    RECEIPT["steps"].append({"action": "native pointer focus", "method": "measured GTK titlebar origin + actual AT-SPI WINDOW extents",
        "position": [x,y], "observedFrameOrigin": origin, "widthScanTop": bounds["top"], "localBounds": [rx,ry,rw,rh]})

def product():
    compact = MODE.startswith("product-compact")
    wait(button(name("Add Machine")), "native-toolbar-add")
    wait(button(name("Settings")), "native-toolbar-settings")
    wait(name("Search machines"), "native-search")
    capture("product-machines")
    # Run native transport-independent route actions before the separate
    # physical keyboard test. No profile or preference mutation is saved.
    click(button(name("Add Machine")), "native-toolbar-add-action")
    wait(name("Machine name"), "add-machine-name")
    capture("product-add")
    click(button(name("Cancel")), "add-cancel")
    wait(name("Search machines"), "library-after-add")
    click(button(lambda r: r["name"].startswith("Desktop Linux,")), "desktop-linux-row")
    if compact:
        _, chosen = wait(name("Desktop Linux"), "compact-detail-heading")
        wait(button(lambda r: r["name"] in ("Edit machine", "Edit", "Edit…")), "compact-detail-edit")
        if any(visible(r) and r["name"].startswith("Desktop Linux,") and "Current item" in r["description"] for _, r in walk()):
            raise RuntimeError("compact presentation unexpectedly retained the wide sidebar")
    else:
        _, chosen = wait(lambda r: r["name"].startswith("Desktop Linux,") and "Current item" in r["description"], "desktop-linux-current")
    RECEIPT["steps"].append({"state": "actual selected machine", "presentation": "compact-detail" if compact else "wide-sidebar", "control": chosen})
    capture("product-desktop-linux")
    click(button(lambda r: r["name"] in ("Edit machine", "Edit", "Edit…")), "edit-machine")
    wait(name("Machine name"), "edit-machine-name")
    capture("product-edit")
    click(button(name("Cancel")), "edit-cancel")
    if compact and not any(visible(r) and r["name"] == "Search machines" for _, r in walk()):
        click(button(lambda r: r["name"] in ("Back to Machines", "Machines", "Back")), "detail-back")
    wait(name("Search machines"), "library-after-edit")
    click(button(name("Settings")), "native-toolbar-settings-action")
    _, display = wait(button(name("Display")), "settings-catalog")
    RECEIPT["steps"].append({"state": "actual Settings catalog", "control": display})
    capture("product-settings")
    click(button(name("Display")), "settings-display")
    wait(lambda r: "Force Server-Side Decorations" in r["name"], "display-decorations")
    capture("product-display")
    if compact:
        click(button(lambda r: r["name"] in ("Back to Settings", "Settings", "Back")), "settings-back")
    click(button(lambda r: r["name"] in ("Done", "Close Settings")), "settings-close")
    wait(name("Search machines"), "library-after-settings")
    # Genuine physical keyboard input through the observed nested native XID.
    search, _ = wait(name("Search machines"), "search-focus")
    focus_search(search)
    time.sleep(0.2)
    keyboard("key", "ctrl+a")
    keyboard("type", "--delay", "35", "Travel laptop")
    wait(button(lambda r: r["name"].startswith("Travel laptop,")), "search-result")
    text = wait_search_value("Travel laptop")
    if any(visible(r) and r["name"].startswith("Desktop Linux,") for _, r in walk()):
        raise RuntimeError("nonmatching Desktop Linux remains visible in native search")
    RECEIPT["steps"].append({"state": "actual GTK search text", "value": text})
    capture("product-search")
    keyboard("key", "ctrl+a", "BackSpace")
    wait(button(lambda r: r["name"].startswith("Desktop Linux,")), "search-restored")
    wait_search_value("")
    RECEIPT["steps"].append({"state": "actual GTK search cleared", "value": ""})
    capture("product-search-cleared")

def connect_product_bridge():
    # This is the actual pinned Wawona product, not the native-view fixture.
    # The bridge host and one immutable real wl_shm producer are separate
    # processes, controlled by the workflow. The synthetic auth grant is never
    # included in a receipt, screenshot, argv trace or diagnostic.
    click(button(lambda r: r["name"].startswith("Desktop Linux,")), "bridge-machine")
    wait(lambda r: r["name"].startswith("Desktop Linux,") and "Current item" in r["description"], "bridge-machine-current")
    click(button(lambda r: r["name"] in ("Start Bridge", "Start")), "bridge-start")
    url, _ = wait(lambda r:r["name"]=="Bridge WebSocket URL" and r["role"] in ("text","entry"), "native-bridge-url")
    token, _ = wait(lambda r:r["name"]=="Session token" and r["role"] in ("text","entry","password text"), "native-bridge-token")
    # Actual native editable accessibility interface; no app test hook.
    endpoint = os.environ["WWN_NATIVE_TEST_ENDPOINT"]
    secret = os.environ.pop("WWN_NATIVE_TEST_TOKEN")
    if not url.queryEditableText().setTextContents(endpoint):
        raise RuntimeError("native bridge URL editing refused")
    if editable_text(url) != endpoint:
        raise RuntimeError("native bridge URL did not reflect actual edit")
    if not token.queryEditableText().setTextContents(secret):
        raise RuntimeError("native password editing refused")
    del secret
    RECEIPT["steps"].append({"state":"native profile bridge endpoint and ephemeral test token entered","session":"desk"})
    click(button(name("Connect")), "native-bridge-connect")
    wait(name("Live Wayland CPU frame stream · read-only"), "authenticated-real-wayland-stream", 30)
    image, _ = wait(lambda r:r["name"]=="Wayland frame stream, read-only" and r["role"]=="image", "actual-native-frame-picture")
    return endpoint,image

def product_bridge():
    import hashlib
    endpoint,image=connect_product_bridge()
    capture("product-real-wayland-frame")
    source = Path(os.environ["WWN_NATIVE_TEST_SOURCE"])
    receipt = json.loads(source.with_suffix(".json").read_text())
    if receipt["source"] != "stock gtk4-demo through actual WawonaCore wl_shm" or not receipt["oneImmutableFrame"]:
        raise RuntimeError("wrong causal native source receipt")
    # Compare actual stock Wayland-client pixels with the GTK picture in the
    # product screenshot. The viewport is native AT-SPI allocation, not a
    # fixed crop or OCR. Fit the exact source image to the observed bounds.
    bounds=json.loads((OUT/"native-window-geometry.json").read_text())["after"]
    screenshot=OUT/"product-real-wayland-frame.png"
    origin=surface_origin(screenshot,bounds)
    rect=image.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
    if rect.width<=0 or rect.height<=0:
        raise RuntimeError("actual GTK picture has no frame allocation")
    import runpy, collections
    pixels=runpy.run_path(str(Path(__file__).with_name("native-window-resize.py")))["pixels"]
    sw,sh,raw=pixels(screenshot)
    factor=min(rect.width/receipt["width"],rect.height/receipt["height"])
    w,h=round(receipt["width"]*factor),round(receipt["height"]*factor)
    x=bounds["left"]+rect.x+(rect.width-w)//2
    y=origin+rect.y+(rect.height-h)//2
    if w<80 or h<80 or x<0 or y<0 or x+w>sw or y+h>sh:
        raise RuntimeError(f"actual native frame allocation out of visible viewport: {x,y,w,h}")
    resized=OUT/"actual-source-scaled-for-comparison.png"
    subprocess.run(["convert",str(source),"-resize",f"{w}x{h}!",str(resized)],check=True)
    ew,eh,expected=pixels(resized)
    if (ew,eh)!=(w,h): raise RuntimeError("comparison source dimensions mismatch")
    observed=bytes().join(raw[((y+row)*sw+x)*3:((y+row)*sw+x+w)*3] for row in range(h))
    # Compare the full fitted frame and require informative nonbackground
    # pixels too, so a blank white placeholder cannot pass a pale GTK image.
    mean=sum(abs(a-b) for a,b in zip(expected,observed))/len(expected)
    colors=collections.Counter(expected[i:i+3] for i in range(0,len(expected),3))
    dominant=colors.most_common(1)[0][0]
    informative=[i for i in range(0,len(expected),3)
                 if sum(abs(a-b) for a,b in zip(expected[i:i+3],dominant))>=100]
    matched=sum(sum(abs(a-b) for a,b in zip(expected[i:i+3],observed[i:i+3]))<=100 for i in informative)
    fraction=matched/max(1,len(informative))
    comparison={"sourceSha256":hashlib.sha256(source.read_bytes()).hexdigest(),
        "source":receipt,"observedPicture":[rect.x,rect.y,rect.width,rect.height],
        "observedFittedFrame":[x,y,w,h],"meanAbsoluteRgbError":mean,
        "informativePixels":len(informative),"informativeMatchFraction":fraction}
    (OUT/"actual-frame-comparison.json").write_text(json.dumps(comparison,indent=2)+"\n")
    if len(informative)<50 or mean>22 or fraction<0.65:
        raise RuntimeError("actual native picture does not match real source client pixels")
    RECEIPT["steps"].append({"state":"actual authenticated stock Wayland CPU pixels presented",**comparison})
    close_product_bridge(endpoint,"product-real-wayland-stopped")

def close_product_bridge(endpoint,screenshot_name):
    port=endpoint.split(":")[2].split("/")[0]
    def connected():
        output=subprocess.check_output(["ss","-Htn","state","established"],text=True)
        return [line for line in output.splitlines() if any(part.endswith(":"+port) for part in line.split())]
    if not connected():
        raise RuntimeError("actual authenticated bridge TCP connection absent")
    click(button(name("Close session")), "native-bridge-close-session")
    wait(name("Search machines"), "native-bridge-back-machines")
    deadline=time.monotonic()+8
    while time.monotonic()<deadline and connected(): time.sleep(.1)
    if connected(): raise RuntimeError("native product Close session retained a live TCP connection")
    if any(visible(r) and r["name"].startswith("Live Wayland CPU frame stream") for _,r in walk()):
        raise RuntimeError("native product retained live frame after Close session")
    RECEIPT["steps"].append({"state":"actual product closed session and released authenticated TCP connection"})
    capture(screenshot_name)

def product_pointer():
    # Actual Wawona selected profile, separately authorized native pointer
    # lease, same canonical v2 guest and real xdg wl_shm client as Web.
    endpoint,image=connect_product_bridge()
    client_log=Path(os.environ["WWN_NATIVE_POINTER_CLIENT_LOG"])
    def sample(label,expected,role="Wayland frame stream, read-only",seconds=15):
        deadline=time.monotonic()+seconds
        last=None
        while time.monotonic()<deadline:
            image,_=wait(lambda r:r["name"]==role and r["role"]=="image",label)
            screenshot=OUT/(label+".png")
            capture(label)
            bounds=json.loads((OUT/"native-window-geometry.json").read_text())["after"]
            origin=surface_origin(screenshot,bounds)
            rect=image.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
            import runpy
            pixels=runpy.run_path(str(Path(__file__).with_name("native-window-resize.py")))["pixels"]
            sw,sh,raw=pixels(screenshot)
            scale=min(rect.width/96,rect.height/64)
            w,h=round(96*scale),round(64*scale)
            x=bounds["left"]+rect.x+(rect.width-w)//2
            y=origin+rect.y+(rect.height-h)//2
            if w<300 or h<200 or x<0 or y<0 or x+w>sw or y+h>sh:
                raise RuntimeError(f"actual fitted pointer viewport invalid: {x,y,w,h}")
            actual=[]
            for u,v in ((.25,.25),(.75,.25),(.25,.75),(.75,.75)):
                px,py=int(x+w*u),int(y+h*v)
                sample=[raw[((py+dy)*sw+px+dx)*3:((py+dy)*sw+px+dx)*3+3]
                        for dy in (-2,0,2) for dx in (-2,0,2)]
                actual.append([round(sum(p[c] for p in sample)/len(sample)) for c in range(3)])
            last={"name":label,"actual":actual,"expected":expected,"observedPicture":[rect.x,rect.y,rect.width,rect.height],
                "fitted":[x,y,w,h],"windowHeight":bounds.get("height"),"viewportHeightFraction":h/bounds["height"]}
            if all(max(abs(a-b) for a,b in zip(actual[i],expected[i]))<=12 for i in range(4)):
                RECEIPT["steps"].append(last)
                return last
            time.sleep(.15)
        raise RuntimeError(f"actual native pixels did not match causal Wayland frame: {last}")
    quadrants=[[255,0,0],[0,255,0],[0,0,255],[255,255,255]]
    magenta=[[255,0,255]]*4
    before=sample("pointer-before-grant",quadrants)
    def actual_click(fit):
        x,y,w,h=fit["fitted"]
        keyboard("mousemove",str(int(x+w*.25)),str(int(y+h*.25)),"click","1")
        # The X11 screenshot contains the actual outer native cursor. Park it
        # outside the fitted content without a click or focus operation. The
        # viewer refuses letterbox coordinates, so this cannot inject motion.
        if x < 32: raise RuntimeError("native observer has no left-side parking region")
        subprocess.run(["xdotool","mousemove",str(x-24),str(int(y+h*.25))],check=True)
        RECEIPT["steps"].append({"action":"park native observer outside fitted image","x":x-24,"y":int(y+h*.25)})
    def counts():
        text=client_log.read_text()
        return (text.count("actual wl_pointer press count="),text.count("actual wl_pointer release count="))
    # Same actual fitted image is clicked before permission and after revocation.
    actual_click(before);time.sleep(.3)
    if counts()!=(0,0):raise RuntimeError("read-only native click reached actual Wayland client")
    sample("pointer-read-only-refused",quadrants)
    click(name("Pointer control"),"native-pointer-expander")
    def enter_token(secret):
        obj,_=wait(lambda r:r["name"]=="Pointer control token" and r["role"] in ("text","entry","password text"),"native-pointer-password")
        if not obj.queryEditableText().setTextContents(secret):
            raise RuntimeError("native pointer password editing refused")
        click(button(name("Enable pointer control")),"native-pointer-claim")
    enter_token("wrong_synthetic_pointer_token")
    wait(name("Pointer control denied · read-only"),"native-wrong-pointer-grant")
    if counts()!=(0,0):raise RuntimeError("wrong grant reached actual Wayland client")
    enter_token(os.environ.pop("WWN_NATIVE_TEST_POINTER_TOKEN"))
    wait(name("Live Wayland CPU frame stream · pointer control"),"native-actual-pointer-granted")
    granted=sample("pointer-granted-quadrants",quadrants,"Wayland frame stream, pointer control")
    if granted["viewportHeightFraction"]<.65:
        raise RuntimeError("native session toolbar consumes too much actual tall viewport")
    actual_click(granted)
    deadline=time.monotonic()+15
    while time.monotonic()<deadline and "actual wl_pointer press/release triggered magenta commit" not in client_log.read_text():time.sleep(.1)
    if counts()!=(1,1) or "actual wl_pointer press/release triggered magenta commit" not in client_log.read_text():
        raise RuntimeError("actual Wayland client did not receive exactly one ordered native button pair")
    frame=sample("pointer-after-causal-magenta",magenta,"Wayland frame stream, pointer control")
    RECEIPT["steps"].append({"state":"actual native pointer button press/release caused real wl_shm magenta commit","clientPress":1,"clientRelease":1})
    click(button(name("Release pointer control")),"native-explicit-pointer-release")
    wait(name("Live Wayland CPU frame stream · read-only"),"native-pointer-revoked")
    revoked=sample("pointer-revoked-magenta",magenta)
    actual_click(revoked);time.sleep(.5)
    if counts()!=(1,1):raise RuntimeError("revoked native pointer reached actual Wayland client")
    RECEIPT["steps"].append({"state":"separate grant, read-only and wrong token refused, actual explicit release prevents further native input"})
    close_product_bridge(endpoint,"pointer-session-stopped")


def fixture():
    app_pid = int(sys.argv[3])
    def children():
        result = subprocess.run(["ps", "-o", "comm=", "--ppid", str(app_pid)], text=True, capture_output=True)
        return [line.strip() for line in result.stdout.splitlines()]
    _, status = wait(name("Local CPU client preview · input not connected"), "actual-local-shm-preview", 30)
    if not any("gtk4-demo" in name for name in children()):
        raise RuntimeError("actual stock GTK demo child missing after frame")
    runtime_dirs = list(Path(tempfile.gettempdir()).glob(f"wwn-{app_pid}-*"))
    if not runtime_dirs:
        raise RuntimeError("actual app-private compositor directory missing")
    RECEIPT["steps"].append({"state": "actual generated GtkPicture provider frame delivered", "control": status, "child": "gtk4-demo", "privateSessionCount": len(runtime_dirs)})
    capture("local-gtk-client-fixture")
    click(name("Stop preview"), "stop-local-client")
    wait(name("Preview stopped"), "fixture-stopped")
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline and (any("gtk4-demo" in name for name in children()) or any(p.exists() for p in runtime_dirs)):
        time.sleep(0.1)
    if any("gtk4-demo" in name for name in children()) or any(p.exists() for p in runtime_dirs):
        raise RuntimeError("native provider failed to clean actual child or isolated runtime after removal")
    RECEIPT["steps"].append({"state": "actual child and isolated runtime reclaimed after native view removal"})
    capture("local-gtk-client-stopped")


try:
    if MODE in ("product-layout-observer","product-layout-ui-observer","gtk-layout-reference","fixture-layout-ui-observer"):
        import importlib.util
        spec = importlib.util.spec_from_file_location("native_layout_observer", Path(__file__).with_name("native-layout-observer.py"))
        observer = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(observer)
        observer.observe(globals())
    else:
        (fixture if MODE == "fixture" else product_bridge if MODE == "product-bridge-1280" else product_pointer if MODE == "product-pointer-1280" else product)()
    RECEIPT["passed"] = True
except Exception as error:
    RECEIPT["error"] = str(error)
    try:
        capture(MODE + "-failure")
    except Exception as capture_error:
        RECEIPT["captureError"] = str(capture_error)
    raise
finally:
    (OUT / (MODE + "-interaction.json")).write_text(json.dumps(RECEIPT, indent=2) + "\n")
