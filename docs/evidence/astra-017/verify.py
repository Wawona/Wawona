"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={39: ('d568e5d13ff30673842ccf8547b85501a4d713c0', '1ed67d1ba8af58e07ad98738d029d68ea693a7b3'),40: ('0a37a324c8f1bf38bd9c64562cb73e8d9a6026d2', '1ed67d1ba8af58e07ad98738d029d68ea693a7b3')}
pins[41]=('057ca8ed5ab361722f306ea2a6c07f2b22d7a1a8',pins[40][1])
def require(ok,case):
    if not ok:raise SystemExit(str(case))
def hashes(f):
    return {k:v for v,k in (line.split('  ',1) for line in f.read_text().splitlines())}
for n,pair in pins.items():
    d=root/f'build{n}'
    f=d/'Wawona.app.astra-receipt'
    attrs=dict(line.split('=',1) for line in f.read_text().splitlines()[:8])
    art=hashes(d/'artifacts.sha256')
    art.update(hashes(d/'plan.sha256'))
    require(pair==(attrs['product'],attrs['framework']),n)
    require(hashlib.sha256(f.read_bytes()).hexdigest()==art[f.name],n)
    require(art['link.map']==attrs['link_map_sha256'],n)
    require(art['Wawona.app/Wawona']==attrs['executable_sha256'],n)
    require((d/f'modern-installed{n}.sha256').exists(),n)
    for install in d.glob('*-installed*.sha256'):
        for key,value in hashes(install).items():
            require(art['Wawona.app/'+key]==value,install)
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
        empty=(run/'empty.ax').read_text()
        require('wwn.machines.row.north' not in empty and 'inspector-edit' in empty,(run,'empty'))
        require(empty.count("'machine-add'")==1 and empty.count("'tab-settings'")==1,(run,'global'))
        frame('landscape-add','add-cancel')
        print(run.name,'verified')
save=root/'modern-save-light-40'
require((save/'exit').read_text().strip()=='0',save)
require("label: 'Save', Disabled" in (save/'invalid.ax').read_text(), 'invalid')
require("value: North17" in (save/'reopened.ax').read_text(), 'reopened')
require("identifier: 'wwn.machines.row.north', label: 'North," in (save/'restored.ax').read_text(), 'restored')
for n,expected in [(40,(17,18,36)),(41,(13,18,18))]:
    run=root/f'modern-fit{n}'
    require((run/'exit').read_text().strip()=='0',run)
    metrics=(root/f'label{n}.txt').read_text()
    m=re.search(r'font-size: ([\d.]+)pt .*actual=.*\{330, ([\d.]+)\}\} fit=\{[\d.]+, ([\d.]+)\}',metrics)
    require(m and tuple(map(float,m.groups()))==expected,metrics)
    require((run/'fit.png').stat().st_size>0,run)
print('Editor persistence and default text measurements verified')
require((root/'modern-fitXL41/exit').read_text().strip()=='0','XXXL test')
require(re.search(r'font-size: 19\.00pt .*actual=.*\{330, 48\}\} fit=\{[\d.]+, 48\}',(root/'labelXL41.txt').read_text()),'XXXL fit')
run=root/'modern-bounds42'
require((run/'exit').read_text().strip()=='0',run)
probe=(root/'bounds42.txt').read_text()
for x,term in [(332,'Hide Sidebar'),(758,'machine-add'),(814,'tab-settings')]:
    require(frame('bounds',term)==[x-18,28,36,36],term)
    require(re.search(rf'^center={x} .*frame=.+\nsamples=1936/1936$',probe,re.M),term)
for point in ['419, 112','492, 112']:
    require('point={'+point+'} Wawona.SceneButton configured=1' in probe,point)
require('point={196, 356} UISearchBarTextField' in probe,'search')
print('XXXL label and toolbar point routing verified')
