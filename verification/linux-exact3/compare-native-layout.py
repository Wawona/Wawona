"""Compare actual native geometry without claiming visual acceptance."""
import json, math
from pathlib import Path
def valid_rect(v):
    return isinstance(v,(list,tuple)) and len(v)==4 and all(type(x) in (int,float) and math.isfinite(x) for x in v) and v[2]>0 and v[3]>0
e=Path("evidence")
def rows(profile):
    p=e/profile/"layout-ledger.json"
    return [r for r in json.loads(p.read_text()) if r.get("event")=="stable native layout"] if p.exists() else []
p=rows("product-layout-ui-observer");r=rows("gtk-layout-reference")
expected=[(route,w) for route in ("machines","settings") for w in (540,900,1280,900,540)]
def keys(rows):return [(v["route"],v["width"]) for v in rows]
comparisons=[]
for i,(route,width) in enumerate(expected):
    required={"selectedRow","title","search","detail"} if route=="machines" else {"selectedRow","title","settingControl","detail"}
    if i>=len(p) or i>=len(r) or keys(p[:i+1])!=expected[:i+1] or keys(r[:i+1])!=expected[:i+1]:
        comparisons.append({"route":route,"width":width,"status":"missing matched native observation","missingExpectedMetrics":sorted(required)});continue
    x,y=p[i],r[i]
    actual=x["verifiedRouteState"];stock=y["verifiedRouteState"]["measured"]["widgets"]
    fields={"selectedRow":"currentMachine" if route=="machines" else "sectionRow","title":"detail" if route=="machines" else "section","search":"search","settingControl":"setting","detail":"detailPane"}
    witness=actual.get("detailWitness",{})
    metrics={}
    for k,v in fields.items():
        admitted=(k!="title" or witness.get("titleQualified") is True) and (k!="settingControl" or witness.get("settingQualified") is True)
        if admitted and k in stock and isinstance(actual.get(v),dict) and valid_rect(actual[v].get("window")) and valid_rect(stock[k]):
            a=actual[v]["window"];b=stock[k]
            metrics[k]={"productWindowExtents":a,"stockGtkAllocation":b,"widthDelta":a[2]-b[2],"heightDelta":a[3]-b[3]}
    missing=sorted(required-set(metrics))
    # A matching, clipped or letter-wrapped heading cannot pass a geometry check.
    issues=list(witness.get("geometryIssues",["detail witness missing"]))
    if "title" in metrics and metrics["title"]["productWindowExtents"][3]>2*metrics["title"]["stockGtkAllocation"][3]:issues.append("detail title exceeds twice native reference height")
    geometry_ok=witness.get("geometryQualified") is True and not issues and not missing
    comparisons.append({"route":route,"width":width,"matchedViewport":abs(x["frame"]["width"]-y["frame"]["width"])<=8 and abs(x["frame"]["height"]-y["frame"]["height"])<=8,
                        "productScreenshotSha256":x["captureSha256"],"stockScreenshotSha256":y["captureSha256"],
                        "metrics":metrics,"missingExpectedMetrics":missing,"detailGeometryIssues":issues,"detailGeometryQualified":geometry_ok,
                        "status":"detail geometry failed" if not geometry_ok else "matched metric inputs only",
                        "note":"Different coordinate sources; compare logical width/height only, not position; no visual grade."})
result={"productObservations":len(p),"referenceObservations":len(r),"matched":comparisons,"referenceOnly":True,"visualAcceptance":False}
(e/"native-stock-comparison.json").write_text(json.dumps(result,indent=2)+"\n")
assert keys(p)==expected and keys(r)==expected and all(c.get("matchedViewport") and c.get("detailGeometryQualified") is True and "title" in c.get("metrics",{}) and not c["missingExpectedMetrics"] for c in comparisons)
