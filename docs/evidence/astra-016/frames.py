"""Read UIKit geometry from the archived XCUITest trees in points."""
import re
from pathlib import Path
root=Path(__file__).resolve().parent
def boxes(lines,term):
    for line in lines:
        if term not in line: continue
        match=re.search(r'\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}',line)
        if match: yield tuple(map(float, match.groups()))
def overlap(a,b):
    return max(0,min(a[0]+a[2],b[0]+b[2])-max(a[0],b[0])) if max(a[1],b[1]) < min(a[1]+a[3],b[1]+b[3]) else 0
def measure(f):
    lines=f.read_text().splitlines()
    first=lambda term: next(boxes(lines,term),None)
    width,height=first('Window (Main)')[2:]
    fields=list(boxes(lines,'SearchField,'))
    if not fields:return
    x,y,w,h=fields[0]
    tab=first("'tab-machines'")
    close=first("label: 'close'") or first("label: 'Cancel'")
    action=first("'machine-add'")
    k=first('Keyboard,')
    top=height
    if k:
        top=k[1]
        # The system prediction strip is a separate scroll view immediately above the keys.
        for sx,sy,sw,sh in boxes(lines,'ScrollView,'):
            if sx==k[0] and sw==k[2] and abs(sy+sh-k[1])<1:top=sy
    print(f.parent.name,f.stem,len(fields),(x,y,w,h),'width',round(w/width,3),'top',round(y/height,3),'gap',round(top-y-h,1),'overlap',round(max([overlap(t,c) for t in [tab] if t for c in [action,fields[0]] if c]+[0]),1),'close',close)
for f in sorted(root.glob('*/*.ax')):measure(f)
