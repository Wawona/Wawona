"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={
27:('e8720d9d3ff0fe5a6aaff9d92bebee3b2b805aa0','ca6bae44d1c7178c45d549f3f3a7f6904e9b7987'),
28:('c6da914da654bd0c3b4ac1c879b7f4b10ab93128','03b4bf73ba141f5ddb3193df19ae855b29a10ac3'),
29:('e271e75cb0e3cde29340ef9fe7724b5adf922521','c4e1ec02ab4b936c7c19fdda2cdda6cc8608f092'),
30:('b751c8194c237e4d74008d68d41f9b4174087fc3','e28bbae03d5fe9d54a35f5497112066438ebdf83')}
def require(ok,case):
    if not ok:raise SystemExit(str(case))
def hashes(f):
    return {k:v for v,k in (line.split('  ',1) for line in f.read_text().splitlines())}
for n,pair in pins.items():
    d=root/f'build{n}'
    f=d/'Wawona.app.astra-receipt'
    attrs=dict(line.split('=',1) for line in f.read_text().splitlines()[:8])
    art=hashes(d/'artifacts.sha256')
    require(pair==(attrs['product'],attrs['framework']),n)
    require(hashlib.sha256(f.read_bytes()).hexdigest()==art[f.name],n)
    require(art['link.map']==attrs['link_map_sha256'],n)
    require(art['Wawona.app/Wawona']==attrs['executable_sha256'],n)
    require((d/f'modern-installed{n}.sha256').exists(),n)
    for install in d.glob('*-installed*.sha256'):
        for key,value in hashes(install).items():
            if key!='hello.plan':require(art['Wawona.app/'+key]==value,install)
def frame(name,needle):
    line=next(l for l in (run/(name+'.ax')).read_text().splitlines() if needle in l)
    return list(map(float,re.search(r'\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}',line).groups()))
def rests(name):
    x,y,w,h=frame(name,'SearchField,')
    _,_,width,height=frame(name,'Window (Main)')
    ax,ay,aw,ah=frame(name,"'machine-add'")
    tx,ty,tw,th=frame(name,"'tab-machines'")
    require(y>height/2 and abs(y+h/2-ay-ah/2)<3 and ax>x+w,(run,name,'alignment'))
    require(ax+aw<=tx or ay+ah<=ty,(run,name,'overlap'))
run=root/'modern-phone-light-27'
require((run/'exit').read_text().strip()=='65','earlier Close lookup')
run=root/'modern-phone-light-29'
rests('rotated')
require((run/'exit').read_text().strip()=='65','earlier Back failure')
for theme in ['light','dark']:
    run=root/f'modern-phone-{theme}-28'
    require(frame('rotated','SearchField,')[1]<frame('rotated','Window (Main)')[3]/2,run)

for n,y in ((29,134),(30,178)):
    run=root/f'modern-phone-light-{n}'
    require(frame('machines-active','SearchField,')[1:3]==[y,538],n)
    require(frame('machines-active','Keyboard,')[1]==222,n)
require((run/'exit').read_text().strip()=='65','first width check')
print("Receipts and active keyboard geometry checked. See exit files for individual run results.")
run=root/'modern-phone-light-30b'
require((run/'exit').read_text().strip()=='65','Back gate')
for name in ('machines-rest','machines-closed','rotated'):rests(name)
for key in ('machines','settings'):
    require('Filtered '+key+' true' in (run/'tests.log').read_text(),key)
    require(frame(key+'-typed','SearchField,')[1:3]==[178,538],key)
require('413: error:' in (run/'tests.log').read_text(),run)
print('Verified measured states through rotation. Portrait Back remains failed.')
