"""Measure the visible selected fill separately from the AX selection trait."""
from pathlib import Path
import subprocess,sys,re,tempfile
root=Path(__file__).resolve().parent
def read(tool,folder,name,term):
    f=folder/(name+'.png')
    if not f.exists(): f=root/(folder/(name+'.ref')).read_text().strip()
    lines=(folder/(name+'.ax')).read_text().splitlines()
    def box(line):
        return list(map(float,re.search(r"\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}",line).groups()))
    _,_,w,h=box(next(l for l in lines if 'Window (Main)' in l))
    matches=[box(l) for l in lines if term in l and 'Selected' in l and l.startswith('Button,')]
    if len(matches)!=1:raise SystemExit((folder,term,matches))
    x,y,width,height=matches[0]
    if height<44 or y<0 or y+height>h:raise SystemExit((folder,name,'bounds'))
    # A strip clear of symbols, labels, status, separators and rounded corners.
    def sample(delta):
        return subprocess.check_output([tool,f,'2',str(int(w>h)),str(x+width*0.67),str(y+delta),'12','6'],text=True).strip()
    print(folder.name,name,(x,y,width,height),sample(height/2-3),sample(-9))
with tempfile.TemporaryDirectory() as d:
    tool=Path(d)/'pixel'
    subprocess.run(['xcrun','swiftc',root/'pixel.swift','-o',tool],check=True)
    for run in sys.argv[1:]:
        folder=root/run
        read(tool,folder,'return' if 'legacy' in run else 'machines','wwn.machines.row.')
        read(tool,folder,'bridge-closed' if 'legacy' in run else 'bridge','settings-section-bridge')
