"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={
31:('936c98ac18ded8ca43e4a64d4a1d53b147ae6dcc','3fe047097de66333fa9e4154c68aca92a0215f95'),
32:('0fc6e2f8689cf31a8c5e52005c1df557ead850ea','3fe047097de66333fa9e4154c68aca92a0215f95'),
35:('23b869c12ac7799361108ba3753e9fba7ac26e74','3fe047097de66333fa9e4154c68aca92a0215f95'),
36:('513f9be724a07eaf0bb97eb6fb69db09c8be5b49','3fe047097de66333fa9e4154c68aca92a0215f95')}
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
build=31
run=root/'modern-back30c'
require((run/'exit').read_text().strip()=='65','negative control')
require('wwn.machines.row.north' not in (run/'back.ax').read_text(),run)
for theme in ('light','dark'):
    run=root/f'modern-phone-{theme}-{build}'
    require((run/'exit').read_text().strip()=='0',run)
    for name in ('machines-rest','rotated'):
        rests(name)
    for key,selected,missing in [('machines','wwn.machines.row.north','wwn.machines.row.test'),('settings','settings-section-display','settings-section-input')]:
        name=key+'-typed'
        x,y,w,h=frame(name,'SearchField,')
        require(w>frame(name,'Window (Main)')[2]/2 and y+h<frame(name,'Keyboard,')[1],(run,name))
        for phase in ('typed','closed'):
            lines=(run/f'{key}-{phase}.ax').read_text()
            require(any(selected in l and 'Selected' in l for l in lines.splitlines()),(run,key,phase))
            require((missing in lines)==(phase=='closed'),(run,missing,phase))
    frame('back','wwn.machines.row.north')
    frame('library',"'machine-add'")
    frame('add',"'add-cancel'")
run=root/'modern-phone-light-32'
require((run/'exit').read_text().strip()=='65','redundant system Back')
require('XCTAssertFalse failed' in (run/'tests.log').read_text(),run)
for theme in ('light','dark'):
    run=root/f'modern-phone-{theme}-36'
    require((run/'exit').read_text().strip()=='0',run)
    rests('rotated')
    frame('back','wwn.machines.row.north')
    for name,cancel,save in [('add','add-cancel','add-save'),('edit','edit-cancel','add-save-body')]:
        ax=(run/(name+'.ax')).read_text()
        require('BackButton' not in ax and ax.count("label: 'Cancel'")==1,(run,name))
        require(frame(name,cancel)[0]<frame(name,save)[0],(run,name))
print('Verified build, installed hashes, negative control and both phone flows')
run=root/'modern-phone-light-35'
require((run/'exit').read_text().strip()=='65' and '442: error:' in (run/'tests.log').read_text(),run)
for theme in ('light','dark'):
    for version,y in ((31,156),(36,122)):
        run=root/f'modern-phone-{theme}-{version}'
        require(frame('machines-rest','wwn.machines.row.north')==[78,y,270,54],run)
        require(frame('machines-rest','machine-options')==[304,78,44,44],run)
    for key in ('machines','settings'):
        field=frame(key+'-typed','SearchField,')
        require(field==[140,178,538,28],(run,field))
        require(frame(key+'-typed','Keyboard,')[1]==222,run)
