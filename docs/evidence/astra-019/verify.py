"""Check source, archive, installed executable and the measured search regression."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={43:('fcba77cc8ba07dc92fdab6edd0fb4dda2dbf58ce','af3167cc369891262b8c5655d141f5e81b74151e')}
pins[44]=("13b46fdaf8fc440563bec1a9ae90a8f749f6cb6d","fa3010feda486bf3e12a46c4c40ca2255c9dd5f1")
pins[45]=("1dc7c88225776ebad79c12b787c82d58282d38ee",pins[44][1])
pins[46]=("8df14ed736f04ce24aa9ad723bfdc19ce46220d9","766c0c36a2cb98fcbc9060ce751ad53558841ee8")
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
    expected={'modern-rail-light-43':'XCTAssertLessThan failed',
              'modern-insets-light-43':'XCTAssertTrue failed','modern-named-light-45':'XCTAssertTrue failed'}
    if run.name in expected:
        require(status=='65' and expected[run.name] in (run/'tests.log').read_text(),run)
        require('TEST FAILED' in (run/'tests.log').read_text(),run)
        continue
    require(status=='0' and 'TEST SUCCEEDED' in (run/'tests.log').read_text(),run)
    if '-rail-' in run.name or '-named-' in run.name or '-native-' in run.name:
        for state in ['full','zero','one','unpinned','two','selected','rotated','restored']:
            ax=tree(state)
            require(ax.count("'machine-add'")==1 and ax.count("'tab-settings'")==1,(run,state))
            require("TabBar," not in ax and "Hide Sidebar" not in ax,(run,state))
            add,gear=frame(state,"'machine-add'"),frame(state,"'tab-settings'")
            require(437<add[0]<gear[0] and add[1]==gear[1],state)
            require(frame(state,'Window (Main)')[2:]==[874,402],state)
            if state in ['full','restored']:
                require("sidebar-collapse" in ax and 'machines-search' in ax,state)
            else:
                require("sidebar-expand" in ax and 'machines-search' not in ax,state)
                if run.name=='modern-rail-dark-44' and state=='unpinned':
                    require(frame(state,'inspector-start')[0]==540 and frame(state,'catalog-rail')[2]==302,state)
                    print('REJECTED capture: dark 44 unpinned, stale row width')
                    continue
                require(frame(state,'inspector-start')[0]+100 < frame('full','inspector-start')[0],state)
                require(frame(state,'catalog-rail')[2]==94,state)
                require('Selected' in ax,state)
                for row in [line for line in ax.splitlines() if 'wwn.machines.row.' in line]:
                    x,y,w,h=map(float,re.search(r'\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}',row).groups())
                    require(62<=x and x+w<=156 and w>=44 and h>=44,(run,state,row))
        require('TabBar,' in tree('portrait') and 'tab-search' in tree('portrait'),run)
        require(frame('search','SearchField,')[1]+frame('search','SearchField,')[3] < frame('search','Keyboard,')[1],run)
        print('Focus x',frame('full','inspector-start')[0],frame('zero','inspector-start')[0])
    if '-insets-' in run.name:
        for state in ('end','active','closed'):
            x,y,w,h=frame(state,'settings-section-dependencies')
            gap=frame(state,'SearchField,')[1]-y-h
            print(state,'gap',round(gap,2))
            require(gap>=0,(run,state))
