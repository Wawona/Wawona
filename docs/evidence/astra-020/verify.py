"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={47:("fa3f78a488ffa316142ea4cd5c1fad19811a7904","c893e7e6407d353d840766b9d8cf8ee64611c1f9")}
pins[48]=('4e88747479e49ac3cebfbe45653b28320c8d11d1','653d21d6cd4b4fcd4b5feee6bfe781e91205440b')
pins[49]=('c0287bf8322abdd02891f98add47fbb12c7a7db0','38b9b24622cdede7fa93d34b411943a14d88c1c8')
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
def tree(state):
    return (run/(state+'.ax')).read_text()
for run in sorted(root.glob('modern-*')):
    status=(run/'exit').read_text().strip()
    print(run.name,'exit',status)
    if run.name=='modern-phone-light-48':
        require(status=='65' and 'XCTAssertEqual failed' in (run/'tests.log').read_text(),run)
        require(frame('empty',"'Machines'")[3]==0 and "'machine-add'" not in tree('empty'),run)
        continue
    if run.name=='modern-retry-return-light-48':
        require(status=='65' and '("2") is not equal to ("1")' in (run/'tests.log').read_text(),run)
        continue
    if '-ownership-' in run.name:
        for state in ['empty','dismissed','machines-rest']:
            require(tree(state).count("'machine-add'")==1, (run,state))
            require(frame(state,"'machine-add'")[0]<364, (run,state))
        require("'add-cancel'" in tree("landscape-add"),run)
    require(status=='0' and 'TEST SUCCEEDED' in (run/'tests.log').read_text(),run)
    if '-clearance-' in run.name or '-native-' in run.name:
        for state in ['full','zero','one','unpinned','two','selected','rotated','restored']:
            ax=tree(state)
            require(ax.count("'machine-add'")==1 and ax.count("'tab-settings'")==1,(run,state))
            require("TabBar," not in ax and "Hide Sidebar" not in ax,(run,state))
            add,gear=frame(state,"'machine-add'"),frame(state,"'tab-settings'")
            require(add[0]+add[2] <= frame(state,'inspector-start')[0] and gear[0]>437,state)
            require(frame(state,'Window (Main)')[2:]==[874,402],state)
            if state in ['full','restored']:
                require("sidebar-collapse" in ax and 'machines-search' in ax,state)
            else:
                require("sidebar-expand" in ax and 'machines-search' not in ax,state)
                require(frame(state,'inspector-start')[0]+100 < frame('full','inspector-start')[0],state)
                width=frame(state,'catalog-rail')[2]
                if '-clearance-' in run.name:
                    require(add[0]>=62 and add[0]+add[2] <= frame(state,'sidebar-expand')[0],state)
                    require(112<=width<=160,(state,width))
                else:
                    require(width==94,state)
                require('Selected' in ax,state)
                for row in [line for line in ax.splitlines() if 'wwn.machines.row.' in line]:
                    x,y,w,h=map(float,re.search(r'\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}',row).groups())
                    require(62<=x and x+w<=62+width and w>=44 and h>=44,(run,state,row))
        require('TabBar,' in tree('portrait') and 'tab-search' in tree('portrait'),run)
        x,y,w,h=frame('autofocus','SearchField,')
        _,top,_,height=frame('autofocus','Keyboard,')
        require(0 < y+h < top < 402 and height>0 and top+height<=402,run)
        require("value: North" in tree('search'),run)
        if '-clearance-' in run.name:
            require(frame('settings',"'tab-machines'")[2]>44,run)
        require("label: 'Done'" in tree('settings'),run)
        require("TabBar," in tree("back"),run)
        print('Focus x',frame('full','inspector-start')[0],frame('zero','inspector-start')[0])
    if '-insets-' in run.name:
        for state in ('end','active','closed'):
            x,y,w,h=frame(state,'settings-section-dependencies')
            gap=frame(state,'SearchField,')[1]-y-h
            print(state,'gap',round(gap,2))
            require(gap>=0,(run,state))
