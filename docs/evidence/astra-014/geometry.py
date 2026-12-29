"""AX coordinates in points, from the same orientation and simulator."""
from pathlib import Path
import re
root=Path(__file__).resolve().parent
def rows(f):
    for line in f.read_text().splitlines():
        m=re.search(r"\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}",line)
        if m: yield (line,*map(float,m.groups()))
def metrics(f):
    elements=list(rows(f))
    def find(term):return [r for r in elements if term in r[0]]
    w,h=find("Window (Main)")[0][3:]
    bars=find('NavigationBar,')
    if not bars:return
    start,side=bars[0][2],bars[0][4]
    detail=bars[-1][4] if len(bars)>1 else None
    y=lambda term:next((r[2] for r in find(term)),None)
    stock='stock' in f.parent.name
    first='Cell,' if stock else ("settings-section-" if f.stem=="bridge" else "wwn.machines.row.")
    limit=y("TabBar,") or h
    visible=[r for r in find(first) if r[1]<100 and r[2]>=start+side-0.5 and r[2]+r[4]<=limit]
    title=next((r[2] for r in find("StaticText,") if r[1]>275 and r[2]<start+(detail or side)),None)
    control=next((r[2] for r in find("Cell,") if r[1]>=300),None) if stock else y("'select-guestRuntime'") or y("'inspector-start'")
    return [int(w),start,side,detail,start+side,title,y('SearchField,'),control,len(visible),min((r[4] for r in visible),default=None)]
print("run/state width navY sidebarH detailH sidebarEnd detailTitleY searchY detailControlY fullSidebarRows minRowH")
for f in sorted(root.glob('pad*/*.ax')):
    if f.stem in ('bridge','machines') or 'stock' in f.parent.name:
        if 'dark' in f.parent.name:continue
        print(f.parent.name+'/'+f.stem,*(metrics(f) or []))
