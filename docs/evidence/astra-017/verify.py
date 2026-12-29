"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={39: ('d568e5d13ff30673842ccf8547b85501a4d713c0', '1ed67d1ba8af58e07ad98738d029d68ea693a7b3')}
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
for build in pins:
    for theme in ('light','dark'):
        run=root/f'modern-phone-{theme}-{build}'
        require((run/'exit').read_text().strip()=='0',run)
        for name in ('machines-rest','settings-rest','rotated','pinned'):
            tree=(run/(name+'.ax')).read_text()
            require('TabBar,' not in tree and tree.count('SearchField,')==1,(run,name))
            x,y,w,h=frame(name,'SearchField,')
            require(y+h/2>338,(run,name))
            screen=frame(name,'Window (Main)')[2]
            require(frame(name,'Hide Sidebar')[0]<screen/2,(run,name))
            if name=='settings-rest':
                require(frame(name,"'tab-machines'")[0]>screen-110,(run,name))
            else:
                add=frame(name,"'machine-add'")
                gear=frame(name,"'tab-settings'")
                require(add[0]>screen/2 and gear[0]>screen-110,(run,name))
                require(frame(name,"'inspector-edit'")[0] < add[0],(run,name))
                require(add[0]+add[2]<gear[0] and add[1]==gear[1] and add[1]<y,(run,name))
                require(tree.count("'machine-add'")==1,(run,name))
        for key in ('settings','machines'):
            name=key+'-typed'
            x,y,w,h=frame(name,'SearchField,')
            require(w>437 and y+h<frame(name,'Keyboard,')[1],(run,name))
        frame('portrait','TabBar,')
        frame('back','wwn.machines.row.north')
        for name,cancel,save in [('add','add-cancel','add-save'),('edit','edit-cancel','add-save-body')]:
            ax=(run/(name+'.ax')).read_text()
            require('BackButton' not in ax and ax.count("label: 'Cancel'")==1,(run,name))
            require(frame(name,cancel)[0]<frame(name,save)[0],(run,name))
        print(run.name,'verified')
