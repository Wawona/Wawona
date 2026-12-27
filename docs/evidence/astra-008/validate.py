from pathlib import Path
import json, hashlib, subprocess, re
sha=lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
out=Path('.build/receipts/astra008-final')
result={}
for target in ('ios','ipados'):
 p=out/target
 exe=p/'Wawona.app/Wawona'
 backend=json.loads((p/'common.json').read_text())
 origin=dict(l.split('=',1) for l in (p/'Wawona.app.astra-receipt').read_text().splitlines()[:8])
 for key,part in [('backend_sha256','common.json'),('link_map_sha256','link.map'),('libwawona_sha256','libwawona.a'),('executable_sha256','Wawona.app/Wawona')]:
  assert origin[key] == sha(p/part),key
 assert origin['product']==backend['product']=='3f0e1163a5cadd349b67e75a9434102463c392d5'
 assert origin['framework']=='3f3541f419f6061d67e5f988291e70215fa776bd'
 assert origin['smithay_source']==backend['source']['source_key']=='9cb977acc4f1a2e3560c8d94290a0b9a016f8650e197d09ac3cebef3ef44c334'
 mapdata=(p/'link.map').read_bytes()
 members=re.findall(rb'^\[ *\d+\] .*libwawona\.a\(([^)]+)\)$',mapdata.split(b'# Sections:',1)[0],re.M)
 arc=subprocess.check_output(['xcrun','ar','-t',p/'libwawona.a']).splitlines()
 assert set(members)<=set(arc)
 ids={x.split(b'.')[0].decode() for x in members if x.startswith(b'smithay-')}
 assert len(ids)==1
 lib,=Path('target/aarch64-apple-ios-sim/debug/build/smithay').glob('*/out/lib'+ids.pop()+'.rlib')
 sig=subprocess.run(['xcrun','codesign','-v','--strict',exe.parent],capture_output=True)
 assert sig.returncode==0
 result[target]=dict(profile=origin,command=['cargo','xtask','build',target],exit=0,
    platform='IOSSIMULATOR',device_family=[1,2],minos='17.0',sdk='27.3',executable_bytes=exe.stat().st_size,
    signing='adhoc',codesign_verify=sig.returncode,linked_members=len(members),smithay_members=sum(x.startswith(b'smithay-') for x in members),
    smithay_rlib=lib.name,smithay_rlib_sha256=sha(lib),smithay_rlib_bytes=lib.stat().st_size,
    raw_files={f.name:dict(sha256=sha(f),bytes=f.stat().st_size) for f in [p/'Wawona.app/Info.plist',p/'Wawona.app.astra-receipt',p/'product.json',p/'link.map',p/'common.json',p/'libwawona.a',exe]})
assert result['ios']['profile']['executable_sha256']==result['ipados']['profile']['executable_sha256']
print(json.dumps(result,indent=2))
