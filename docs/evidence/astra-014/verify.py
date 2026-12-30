"""Scan retained native switch tracks in sRGB. Run on macOS with Xcode."""
from pathlib import Path
import hashlib, re, subprocess, tempfile
root=Path(__file__).resolve().parent
def require(test,reason):
    if not test: raise SystemExit(str(reason))
def digest(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def check(folder):
    require((folder/'exit').read_text().strip()=='0',folder)
    log=(folder/'tests.log').read_text()
    require('passed (' in log and 'failed' not in log,folder)
def image(folder,name):
    f=folder/(name+'.png')
    if not f.exists(): f=root/(folder/(name+'.ref')).read_text().strip()
    return f
expected={'dark':['0091ff','db34f2','ff4245','ff9230','0091ff'],'light':['0088ff','cb30e0','ff383c','ff8d28','0088ff']}
seen={}
def sample(folder,name):
    f=image(folder,name)
    key=digest(f)
    if key in seen:return seen[key]
    ax=(folder/(name+'.ax')).read_text()
    size=re.search(r'Window \(Main\).*?\{\{.*?\}, \{([\d.]+), ([\d.]+)\}',ax)
    w,h=map(float,size.groups())
    scale=3 if folder.name.startswith("modern") else 2
    for row in ax.splitlines():
        if 'Switch,' not in row or 'value: 1' not in row:continue
        xy=re.search(r'\{\{([-\d.]+), ([-\d.]+)\}, \{([\d.]+), ([\d.]+)\}\}',row)
        if not xy:continue
        x,y,dx,dy=map(float,xy.groups())
        if y>=h or y+dy<=0:continue
        col,n=subprocess.check_output([tool,f,str(scale),str(int(w>h)),*xy.groups()],text=True).split()
        if int(n)>=120:
            seen[key]=col
            return col
    raise SystemExit('No visible enabled track '+str(f))
with tempfile.TemporaryDirectory() as tmp:
    tool=Path(tmp)/'sample'
    subprocess.run(['xcrun','swiftc',root/'sample.swift','-o',tool],check=True)
    require(sample(root/'modern-before14','display')=='30d158','baseline')
    for shape in ['compact','wide']:
        for theme,colors in expected.items():
            folder=root/f'modern-accent-{shape}-{theme}-22'
            check(folder)
            for key,color in zip(['display','input','graphics','bridge','return'],colors):
                actual=sample(folder,key)
                require(actual==color,(folder,key,actual,color))
            require('select-logLevel' in (folder/'about.ax').read_text(),'picker')
            require("label: 'Info', Selected" in (folder/'menu.ax').read_text(),'Info')
            print(folder.name,'ok')
    for n in (23,24):
        for dev,shape in [('pad17','wide')]+([('pad27','wide')] if n==23 else []):
            for theme,colors in expected.items():
                folder=root/f'{dev}-accent-{shape}-{theme}-{n}'
                check(folder)
                for key,color in zip(['display','input','graphics','bridge','return'],colors):
                    actual=sample(folder,key)
                    require(actual==color,(folder,key,actual,color))
                require('select-logLevel' in (folder/'about.ax').read_text(),folder)
def manifest(path):
    return {k:v for v,k in (row.split('  ',1) for row in path.read_text().splitlines())}
for n,pin in [(22,'b57b8d6256f74b11f5e24cc6ba326868d80b1eef'),(23,'66dbb9735714e7fe6a28f7ee31a4cfbf694a2094'),(24,'a2646712c6c9ca3b3cd69399d213647dc4b7b1ce'),(25,'f2bb6263795bc8ca6075ec957a5caa43b0bfb64d'),(26,'786bc403b832e7699b74f8370918827d71b2e926')]:
    build=root/f'build{n}'
    receipt=build/'Wawona.app.astra-receipt'
    attrs=dict(line.split('=',1) for line in receipt.read_text().splitlines()[:8])
    require(attrs['product']==pin and attrs['framework']==('40af7c9b98c3f4e094eb06a53801d8583d14f4fd' if n==26 else '5ec65cd4c9999754d12bff6674c6d62a3508624a' if n==25 else '36d88b006e1ff085d71952b91c7119aa70ca8532' if n==24 else '0ba47de3134276db04cb8f7cbd953a2221a040b3'),'pin')
    art=manifest(build/'artifacts.sha256')
    require(digest(receipt)==art[receipt.name] and art['link.map']==attrs['link_map_sha256'],'receipt')
    profile='pad17' if n>=24 else 'modern'
    installed=manifest(build/f'{profile}-installed{n}.sha256')
    require(installed['Wawona']==attrs['executable_sha256'],'app')
    for file in ('Wawona','Info.plist','app.ibc'):
        require(installed[file]==art['Wawona.app/'+file],file)
    for path in build.glob('*-installed*.sha256'):
        require(manifest(path)==installed,path)
for dev in ("pad17","pad27"):
    check(root/f'{dev}-stock14')
    for n in (23,24):
        check(root/f'{dev}-portrait{n}')
        require((root/f'build{n}/{dev}-installed{n}.sha256').is_file(),dev)
split=root/'modern-split23'
check(split)
for state in ('rotated','selected-test','restored','after-north','after-test'):
    ax=(split/(state+'.ax')).read_text()
    require('inspector-edit' in ax and 'wwn.client.tabs' not in ax and 'client-tab-library' not in ax,state)
    require(len(re.findall("identifier: 'wwn.machines.row.[^']+'.*Selected",ax))==1,state)
for key in ('north','test'):
    ax=(split/f'focus-{key}.ax').read_text()
    require('wwn.compositor.surface' in ax and 'wawona-present-'+key in ax and 'session-close-active' in ax,key)
require('wawona-settings-display' in (split/'settings-rotated.ax').read_text(),'Settings')
print('Pinned builds and session selection verified')

for dev in ('pad17','pad18'):
    for n in (25,26):
        d=root/f'{dev}-legacy{n}'
        check(d)
        require((root/f'build{n}/{dev}-installed{n}.sha256').is_file(), dev)
        for name,term in [('return','wwn.machines.row.north'),('bridge-closed','settings-section-bridge')]:
            ax=(d/(name+'.ax')).read_text()
            require(re.search(re.escape(term)+".*Selected",ax),d)
            def bounds(needle):
                row=next(r for r in ax.splitlines() if needle in r)
                return list(map(float,re.search(r'\{\{([-.\d]+), ([-.\d]+)\}, \{([.\d]+), ([.\d]+)\}\}',row).groups()))
            row=bounds(term)
            require(row[3]>=44 and row[0::2]==bounds("SearchField,")[0::2],(d,name,row))
