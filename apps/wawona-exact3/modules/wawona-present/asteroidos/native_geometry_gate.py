"""Independent native product lab geometry parsing and negative-test admission."""
import math
import re

def measured_viewport(trace: str, capture: str) -> tuple[int,int,int,int]:
    matches=re.findall(r'actual native product frame viewport QRectF\((-?[\d.]+),(-?[\d.]+) ([\d.]+)x([\d.]+)\) capture "'+re.escape(capture)+r'"',trace)
    if len(matches)!=1:raise ValueError(f"expected one unique actual native viewport for {capture}")
    values=tuple(map(float,matches[0]))
    if not all(math.isfinite(v) and v==int(v) for v in values) or values[2]<=0 or values[3]<=0:
        raise ValueError("invalid actual viewport geometry")
    return tuple(map(int,values))

def has_testable_letterbox(rect: tuple[int,int,int,int]) -> bool:
    """Whether the actual 96x64 lab client fit has a >=2px side margin."""
    _,_,width,height=rect
    if width<=0 or height<=0:raise ValueError("invalid viewport extent")
    scale=min(width/96,height/64)
    return max((width-96*scale)/2,(height-64*scale)/2)>=2-1e-6
