"""Pure diagnostic regressions; no GTK, app, bridge or simulator launch."""
from pathlib import Path
import runpy
import hashlib
import json
import tempfile
import unittest

witness = runpy.run_path(str(Path(__file__).with_name("native-layout-observer.py")))["detail_witness"]

def node(path, name, role, rect):
    return {"path":path,"name":name,"role":role,"window":rect,"visible":True,"showing":True}

class FixtureGeometry(unittest.TestCase):
    def test_native_frame_dimensions_not_color_heuristic(self):
        fixture=runpy.run_path(str(Path(__file__).with_name("native-layout-observer.py")))["fixture_frame_geometry"]
        frame=node([0],"Flex Scroll Geometry","frame",[0,0,900,900])
        # R5 actual pixel estimator saw 896x845 although mapped GTK was 900x900.
        pixels={"width":896,"height":845,"left":677,"right":1573,"frameTop":135,"frameBottom":980}
        result=fixture([frame],pixels,900)
        self.assertEqual((result["width"],result["height"]),(900,900))
        self.assertEqual(result["pixelEstimate"],pixels)
        for bad in ([0,0,896,900],[0,0,900,845],[0,0,0,900],None):
            frame["window"]=bad
            with self.assertRaises(RuntimeError):fixture([frame],pixels,900)
        frame["window"]=[0,0,900,900]
        frame["showing"]=False
        with self.assertRaises(RuntimeError):fixture([frame],pixels,900)
        frame["showing"]=True
        with self.assertRaises(RuntimeError):fixture([frame,dict(frame)],pixels,900)

class DetailGeometry(unittest.TestCase):
    def setUp(self):
        self.frame=node([0],"Wawona","frame",[0,0,900,900])
        self.outer=node([0,0],"","scroll pane",[0,47,900,853])
        self.sidebar=node([0,0,1],"","scroll pane",[0,47,272,853])
        self.selected=node([0,0,1,1],"Desktop Linux, Remote","push button",[8,70,255,46])
        self.search=node([0,0,1,2],"Search machines","entry",[8,47,255,22])
        self.spoof=node([0,0,1,1,1],"Desktop Linux","label",[8,80,100,21])
        self.pane=node([0,0,2],"","scroll pane",[272,47,628,853])
        self.heading=node([0,0,2,1],"Desktop Linux","heading",[300,70,190,28])
        self.start=node([0,0,2,2],"Start Bridge","push button",[300,110,96,34])
        self.edit=node([0,0,2,3],"Edit machine","push button",[410,110,80,34])
        self.nodes=[self.frame,self.outer,self.sidebar,self.selected,self.search,self.spoof,self.pane,self.heading,self.start,self.edit]

    def check(self):
        return witness(self.nodes,"machines",self.selected,self.search)

    def test_actual_detail_identity(self):
        self.assertTrue(self.check()["geometryQualified"])
        self.assertEqual(self.check()["pane"],self.pane)

    def test_same_name_sidebar_label_is_not_heading(self):
        self.nodes.remove(self.heading)
        self.assertFalse(self.check()["titleQualified"])
        self.spoof["role"]="heading"
        self.assertFalse(self.check()["titleQualified"])

    def test_showing_but_clipped_detail_is_not_visible(self):
        self.pane["window"][2]=46
        self.assertFalse(self.check()["geometryQualified"])
        self.assertFalse(self.check()["titleQualified"])

    def test_ambiguous_or_clipped_heading(self):
        self.nodes.append(node([0,0,2,4],"Desktop Linux","heading",[300,100,190,28]))
        self.assertFalse(self.check()["titleQualified"])
        self.nodes.pop()
        self.heading["window"]=[901,70,190,28]
        self.assertFalse(self.check()["titleQualified"])

    def test_clipped_action_and_no_exclusive_pane(self):
        self.start["window"]=[920,110,96,34]
        self.assertFalse(self.check()["geometryQualified"])
        self.nodes.remove(self.pane)
        self.assertIsNone(self.check()["pane"])

    def test_detail_viewport_must_fit_vertical_native_frame(self):
        self.pane["window"][3]=854
        self.assertFalse(self.check()["geometryQualified"])
        self.pane["window"][3]=853
        self.assertTrue(self.check()["geometryQualified"])

    def test_missing_or_hidden_frame_and_intermediate_ancestor(self):
        self.frame["name"]="Unrelated frame"
        self.assertFalse(self.check()["titleQualified"])
        self.frame["name"]="Wawona"
        self.outer["showing"]=False
        self.assertFalse(self.check()["geometryQualified"])
        self.outer["showing"]=True
        self.nodes.remove(self.outer)
        self.assertFalse(self.check()["titleQualified"])
        self.nodes.append(self.outer)
        self.pane["visible"]=False
        self.assertFalse(self.check()["geometryQualified"])

    def test_nested_settings_scroll_does_not_hide_outer_clip(self):
        self.selected["name"]="Display"
        self.heading.update(path=[0,0,3],name="Display",window=[288,59,236,34])
        self.pane["window"]=[272,105,628,795]
        nested=node([0,0,2,1],"","scroll pane",[272,105,628,1200])
        toggle=node([0,0,2,1,1],"Force Server-Side Decorations","check box",[760,150,50,26])
        nodes=[self.frame,self.outer,self.sidebar,self.selected,self.pane,nested,self.heading,toggle]
        result=witness(nodes,"settings",self.selected)
        self.assertTrue(result["geometryQualified"]);self.assertEqual(result["pane"],self.pane)
        self.pane["window"][2]=46
        result=witness(nodes,"settings",self.selected)
        self.assertFalse(result["geometryQualified"]);self.assertFalse(result["settingQualified"])

class StrictNativeHeader(unittest.TestCase):
    def setUp(self):
        self.helpers=runpy.run_path(str(Path(__file__).with_name("native-layout-observer.py")))
        self.profile=self.helpers["PROFILES"]["Desktop Linux"]
        self.frame=node([0],"Wawona","frame",[0,0,540,900])
        self.sidebar=node([0,0],"","scroll pane",[0,47,272,853])
        self.selected=node([0,0,0],self.profile["row"],"push button",[8,70,255,44])
        self.pane=node([0,1],"","scroll pane",[272,47,268,853])
        self.title=node([0,1,0],self.profile["title"],"heading",[300,70,210,32])
        self.sub=node([0,1,1],self.profile["subtitle"],"label",[300,104,210,21])
        self.nodes=[self.frame,self.sidebar,self.selected,self.pane,self.title,self.sub]
        self.buttons=[]
        for i,(name,caption) in enumerate(self.profile["buttons"]):
            action=node([0,1,i+2],name,"push button",[300,140+i*44,180,40])
            text=node(action["path"]+[0],caption,"label",[310,150+i*44,160,20])
            self.nodes.extend([action,text]);self.buttons.append((action,text))
        self.help=node([0,1,6],self.profile["help"],"label",[300,320,210,40])
        self.endpoint=node([0,1,7],self.profile["subtitle"],"label",[300,370,210,21])
        self.bottom=node([0,1,8],self.profile["bottom"],"label",[300,960,210,40])
        self.nodes.extend([self.help,self.endpoint,self.bottom])
    def check(self):return self.helpers["strict_header_witness"](self.nodes,self.selected,self.pane,self.profile)
    def test_unique_heading_and_header_associated_subtitle(self):
        self.assertTrue(self.check()["qualified"])
        self.nodes.remove(self.sub)
        self.assertFalse(self.check()["qualified"])
        self.nodes.append(self.sub)
        self.title["role"]="label"
        self.assertFalse(self.check()["qualified"])
    def test_missing_duplicate_or_wrong_selection(self):
        self.selected["name"]="Lab box, Remote"
        self.assertFalse(self.check()["qualified"])
        self.selected["name"]=self.profile["row"]
        self.nodes.append(node([0,1,9],self.profile["title"],"heading",[300,70,200,30]))
        self.assertFalse(self.check()["qualified"])
    def test_caption_must_fit_own_button_not_merely_detail(self):
        _,text=self.buttons[1]
        text["window"]=[490,194,30,20]
        self.assertFalse(self.check()["qualified"])
        text["window"]=[310,194,160,20]
        self.assertTrue(self.check()["qualified"])
        text["name"]="Edit"
        self.assertFalse(self.check()["qualified"])
    def test_duplicate_action_hidden_ancestor_and_zero_heading(self):
        action,text=self.buttons[0]
        self.nodes.append(node([0,1,9],action["name"],"push button",action["window"]))
        self.assertFalse(self.check()["qualified"])
        self.nodes.pop()
        self.pane["showing"]=False
        self.assertFalse(self.check()["qualified"])
        self.pane["showing"]=True
        self.title["window"][2]=0
        self.assertFalse(self.check()["qualified"])
    def test_native_scroll_positive_and_fail_closed(self):
        get=self.helpers["native_scroll_state"];verify=self.helpers["scroll_transition"]
        kwargs=(self.nodes,self.pane,self.selected,self.profile["bottom"])
        top=get(*kwargs)
        self.bottom["window"]=[300,800,210,40]
        bottom=get(*kwargs)
        self.bottom["window"]=[300,960,210,40]
        back=get(*kwargs)
        self.assertTrue(verify(top,bottom,back,True))
        self.assertFalse(verify(top,top,back,True))
        bad=dict(bottom);bad["sidebarRows"]=[]
        self.assertFalse(verify(top,bad,back,True))
        self.nodes.remove(self.bottom)
        with self.assertRaises(RuntimeError):get(*kwargs)

class TraceReceipt(unittest.TestCase):
    def test_fixture_detail_geometry_requires_same_node_at_all_boundaries(self):
        geometry=runpy.run_path(str(Path(__file__).with_name("verify-native-geometry-trace.py")))["fixture_geometry"]
        for width in (540,900,1280,900,540):
            detail=width-272
            target="target=(1, 7, 1)"
            st={"gtk-after-paint":[f"rendered=true window={width},900 body={width},853"],
                "scene-node":[f"node=7 generation=1 parent=Some(6) local_rect=(0.0, 0.0, {detail}.0, 853.0) kind=Some(Scroll)"],
                "worker-scene-node":[f"{target} control_rect=(272, 0, {detail}, 853) kind=Scroll role=None"],
                "gtk-before-arrange-node":[f"{target} rect=(272, 0, {detail}, 853) kind=Scroll role=None"],
                "gtk-after-arrange-node":[f"{target} rect=(272, 0, {detail}, 853) kind=Scroll role=None"],
                "gtk-after-paint-node":[f"{target} allocated=true bounds=Some((272.0, 47.0, {detail}.0, 853.0))"]}
            self.assertTrue(geometry(st,width)["qualified"])
            for key in ("scene-node","worker-scene-node","gtk-before-arrange-node","gtk-after-arrange-node","gtk-after-paint-node"):
                bad=dict(st);bad[key]=[st[key][0].replace(str(detail), "40")]
                self.assertFalse(geometry(bad,width)["qualified"],key)
            for y in ("-1.0","48.0"):
                bad=dict(st);bad["gtk-after-paint-node"]=[st["gtk-after-paint-node"][0].replace("47.0",y)]
                self.assertFalse(geometry(bad,width)["qualified"])
            bad=dict(st);bad["gtk-after-paint-node"]=[st["gtk-after-paint-node"][0].replace(target,"target=(1, 8, 1)")]
            self.assertFalse(geometry(bad,width)["qualified"])

    def test_complete_intervals_and_fail_closed_trace(self):
        proof=runpy.run_path(str(Path(__file__).with_name("verify-native-geometry-trace.py")))["proof"]
        widths=(540,900,1280,900,540)
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); all_lines=b"";rows=[]
            for i,width in enumerate(widths):
                rid=i+1;begin=len(all_lines);image=b"\x89PNG\r\n\x1a\nsynthetic parser unit only"+str(i).encode();(root/f"fixture-{i}-{width}.png").write_bytes(image)
                raw=[f"stage=gtk-adjustment-page-size size={width},853",f"stage=worker-action-size size={width},853",
                     f"stage=worker-scene id={rid} controls=1 truncated=false",f"stage=scene-node id={rid}",f"stage=scene-end id={rid} visited=1 truncated=false",f"stage=worker-scene-node id={rid}",
                     f"stage=gtk-before-arrange id={rid} controls=1 truncated=false",f"stage=gtk-before-arrange-node id={rid}",
                     f"stage=gtk-after-arrange id={rid} controls=1 truncated=false",f"stage=gtk-after-arrange-node id={rid}",
                     f"stage=gtk-pending id={rid} sampled_widgets=1 truncated=false",f"stage=gtk-after-paint id={rid} rendered=true window={width},900 body={width},853",f"stage=gtk-after-paint-node id={rid} allocated=true visible=true"]
                all_lines+=b"".join(f"exact-gtk-geometry t_us=1 {line}\n".encode() for line in raw)
                rows.append({"event":"stable native layout","route":"fixture","width":width,"traceLogByteRange":[begin,len(all_lines)],"captureSha256":hashlib.sha256(image).hexdigest()})
            (root/"layout-ledger.json").write_text(json.dumps(rows));(root/"launch.log").write_bytes(all_lines)
            self.assertTrue(proof(root,("fixture",))["complete"])
            # Same-length substitutions preserve byte-range identity while testing false evidence.
            for old,new in ((b"rendered=true",b"rendered=nope"),(b"allocated=true",b"allocated=nope"),(b"visited=1",b"visited=2"),(b"stage=worker-action-size",b"stage=absent-action-size")):
                changed=all_lines.replace(old,new,1);self.assertEqual(len(changed),len(all_lines));(root/"launch.log").write_bytes(changed);self.assertFalse(proof(root,("fixture",))["complete"])
            (root/"launch.log").write_bytes(all_lines)
            (root/"fixture-0-540.png").write_bytes(b"tampered capture")
            self.assertFalse(proof(root,("fixture",))["complete"])

if __name__=="__main__":
    unittest.main()
