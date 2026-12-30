"""Verify framework, product, link map, installed executable and live cell evidence."""
from pathlib import Path
import hashlib,re
root=Path(__file__).resolve().parent
pins={50:("786c795bc3bd83e7b20a70d6be7f4157698d177e","cadc2aad0c76e657ef685f0c687f47a13b1a1156")}
pins[49]=('c0287bf8322abdd02891f98add47fbb12c7a7db0','38b9b24622cdede7fa93d34b411943a14d88c1c8')
pins[51]=('77354898a771f531f16ef67fa1f3b6f20738d1e7','59881c711483f28c1e0f960b4d3c1fb6d6e3b387')
pins[52]=('62a5bcdca735f2a9005786e11b4e6c7ee58dc0b4','1d4386c33b6d63cf9bb9892f963dd0c0549797b3')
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
def test(name,code=0):
    d=root/name
    require((d/"exit").is_file(),f"Missing product or test receipt {name}")
    require(int((d/'exit').read_text())==code,name)
    require(('TEST FAILED' if code else 'TEST SUCCEEDED') in (d/'tests.log').read_text(),name)
    print(name,code)
    return d
def row(ax,key):
    hits=[l for l in ax.splitlines() if f"identifier: '{key}'" in l]
    require(len(hits)==1,(key,hits))
    values=re.search(r'\{\{([\d.-]+), ([\d.-]+)\}, \{([\d.]+), ([\d.]+)\}\}',hits[0])
    return tuple(map(float,values.groups())),hits[0]

test('modern-rows-light-49')
test('modern-fixture-50')
test('modern-rows-light-50',65)
def check_rows(name):
    d=test(name)
    stock=(d/'stock.ax').read_text()
    require('Cell, {{16.0,' in stock and '{370.0, 52.0}' in stock, name)
    for page,identifier,width in [('machines','wwn.machines.row.north',270),
                                   ('settings','settings-section-display',270),
                                   ('portrait','wwn.machines.row.north',370)]:
        hierarchy=(d/(page+'.hierarchy')).read_text()
        ax=(d/(page+'.ax')).read_text()
        frame,line=row(ax,identifier)
        require(frame[2]==width and frame[3]>=44,(page,line))
        if page!='portrait':
            require('Selected' in line,(page,line))
        require('row UICollectionViewListCell ax='+identifier in hierarchy,(page,'missing native cell'))
        require('UIListContentView' in hierarchy,(page,'missing content'))
        require(not any('SceneControl ' in l and 'ax='+identifier+' ' in l and 'hidden=0' in l
                        for l in hierarchy.splitlines()),(page,'duplicate visible control'))
        print(page,identifier,frame)
check_rows('modern-rows-light-51')

def subtitles(name):
    contents=(root/name/'portrait.hierarchy').read_text().splitlines()
    heights=[float(re.search(r'\}, \{[\d.]+, ([\d.]+)\}\}',l).group(1))
             for l in contents if l.startswith('row UILabel ') and 'parent=UIListContentView:' in l
             and 'label=Tab Open ' in l]
    require(len(heights)==2,name)
    print(name,'portrait subtitle heights',heights)
    return heights
require(max(subtitles('modern-rows-light-51'))<5,'expected clipping in 51')
check_rows('modern-rows-dark-51')
for theme in ('light','dark'):
    test('modern-interaction-'+theme+'-51')

def check_fit(name):
    check_rows(name)
    for page in ('portrait','machines','settings'):
        data=(root/name/(page+'.hierarchy')).read_text()
        matches=re.findall(r'row UILabel native text=(.*?) font=([\d.]+) line=([\d.]+) height=([\d.]+) fit=([\d.]+)',data)
        required=['Display','Input'] if page=='settings' else ['North','Test','Tab Open','Tab Open']
        for title,font,line,h,fit in matches:
            if title not in required:continue
            required.remove(title)
            require(float(h)+1/3+0.001 >= float(fit)>0,(page,title,h,fit))
        require(not required,(name,page,required))
    require(min(subtitles(name))>=15,name)

test("modern-fixture-52")
require((root/"pressure52.exit").read_text().strip()=="4","pressure gate")
if __name__=="__main__":
    import sys
    if "--accept-52" in sys.argv:
        for appearance in ("light","dark"):
            check_fit(f"modern-rows-{appearance}-52")
    else:
        print("Archive integrity only. Run --accept-52 to require paired product evidence.")
