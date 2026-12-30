//! Bind an externally executed Apple simulator receipt to real pinned inputs.
//! No simulator execution, upload, archive extraction or release-ledger write.
use super::*;
use std::io::Read;
const MAX_FILE:u64=512*1024*1024;
const MAX_TOTAL:u64=1024*1024*1024;
const SOURCES:[(&str,&str);7]=[
 ("contract","apps/wawona-exact3/app.contract"),
 ("runner","scripts/run_ios_xcuitest.sh"),
 ("client","xtask/src/bin/wwn-shm-handshake.rs"),
 ("client_manifest","xtask/Cargo.toml"),
 ("client_lock","xtask/Cargo.lock"),
 ("ui_test","Tests/ios-xcuitest/WawonaProductUITests.swift"),
 ("host_app","Tests/ios-xcuitest/HostApp.swift"),
];
const STAGES:[&str;6]=["machines","red","green_touch","blue_rotated","stopped","purple_restart"];

pub(crate) fn git(root:&Path,args:&[&str])->R<String>{
 let out=Command::new("git").args(args).current_dir(root).output().map_err(|e|e.to_string())?;
 require(out.status.success(),format!("Git source input refused: {}",args.join(" ")))?;
 String::from_utf8(out.stdout).map_err(|e|e.to_string()).map(|s|s.trim().to_owned())
}
pub(crate) fn source_head(root:&Path)->R<String>{
 let top=git(root,&["rev-parse","--show-toplevel"])?;
 require(Path::new(&top).canonicalize().map_err(|e|e.to_string())?==root.canonicalize().map_err(|e|e.to_string())?,"checkout root required")?;
 let head=git(root,&["rev-parse","HEAD"])?;
 require(sha_format(&head),"invalid checkout HEAD")?;
 git(root,&["diff","--quiet","HEAD","--"])?;
 Ok(head)
}
pub(crate) fn tracked(root:&Path,path:&str)->R<PathBuf>{
 git(root,&["ls-files","--error-unmatch","--",path])?;
 safe_child(root,path)
}
pub(crate) fn exact_pin(text:&str)->R<String>{
 let mut in_framework=false;let mut found=None;
 for l in text.lines().map(str::trim){
  if l.starts_with('['){in_framework=l=="[framework]";continue}
  if !in_framework||l.starts_with('#'){continue}
  if let Some((key,value))=l.split_once('='){
   if key.trim()=="pinned_commit"{
    let v=value.trim().strip_prefix('"').and_then(|s|s.strip_suffix('"')).ok_or("framework pin must be a full quoted commit")?;
    require(found.is_none()&&sha_format(v),"duplicate/mutable framework pin")?;
    found=Some(v.to_owned());
   }
  }
 }
 found.ok_or("missing immutable framework pinned_commit".into())
}
fn bounded_hash(path:&Path,cap:u64)->R<(u64,String)>{
 let mut f=fs::File::open(path).map_err(|e|e.to_string())?;
 let meta=f.metadata().map_err(|e|e.to_string())?;
 require(meta.is_file()&&meta.len()>0&&meta.len()<=cap,"invalid or oversized artifact")?;
 let mut h=Sha256::new();let mut buf=[0u8;65536];let mut n=0u64;
 loop{let got=f.read(&mut buf).map_err(|e|e.to_string())?;if got==0{break} n+=got as u64;require(n<=cap,"artifact grew beyond bound")?;h.update(&buf[..got]);}
 require(n==meta.len(),"artifact size changed during read")?;
 Ok((n,format!("{:x}",h.finalize())))
}
fn bounded_json(path:&Path)->R<Value>{
 require(fs::metadata(path).map_err(|e|e.to_string())?.len()<=4*1024*1024,"oversized JSON receipt")?;
 read(path)
}
fn nonempty(v:&Value)->R<&str>{let s=string(v)?;require(!s.trim().is_empty(),"missing receipt identity")?;Ok(s)}
fn nonzero(v:&Value)->R<u64>{v.as_u64().filter(|n|*n>0).ok_or("expected positive count".into())}
fn check_client(v:&Value,mode:&str,socket:&str,labels:&[(&str,[u64;3])])->R<()>{
 require(v["mode"]==mode&&v["socket"]==socket&&arr(&v["errors"])?.is_empty(),"client mode, socket or errors mismatch")?;
 let frames=arr(&v["frames_sent"])?;let releases=arr(&v["buffers_released"])?;
 require(frames.len()==labels.len()&&releases.len()==labels.len(),"incomplete actual client frame/release sequence")?;
 let mut ids=BTreeSet::new();
 for (f,(label,rgb)) in frames.iter().zip(labels){
  let id=nonzero(&f["buffer_id"])?;
  require(ids.insert(id)&&f["label"]==*label&&f["rgb"]==json!(rgb),"incorrect client frame label/color/buffer identity")?;
  nonzero(&f["w"])?;nonzero(&f["h"])?;
  let ts=f["ts"].as_f64().ok_or("missing frame time")?;
  let r=releases.iter().find(|r|r["buffer_id"]==id).ok_or("missing client buffer release")?;
  require(r["ts"].as_f64().is_some_and(|t|t>=ts),"release preceded frame")?;
 }
 if mode=="full"{
  for key in ["saw_touch_down","saw_touch_motion","saw_touch_up","saw_host_resize_configure"]{require(v[key]==true,"missing native touch or resize callback")?;}
  require(arr(&v["configures"])?.iter().any(|c|c["w"].as_u64().is_some_and(|n|n>0)&&c["h"].as_u64().is_some_and(|n|n>0)),"missing nonzero resize configure")?;
 }
 Ok(())
}
// Current native runner uses one captured, locked Rust executable.
fn args(v:&Value)->R<Vec<&str>>{arr(v)?.iter().map(string).collect()}
fn basename(v:&str)->Option<&str>{Path::new(v).file_name()?.to_str()}
// External execution paths are declarations, not paths on this verifier's machine.
fn declared_path(v:&str)->bool{
 v.starts_with('/')&&v.len()>1&&v[1..].split('/').all(|c|!c.is_empty()&&c!="."&&c!=".."&&!c.chars().any(char::is_control))
}
fn locked_client_build(a:&[&str],checkout:&str,cwd:&str)->bool{
 a.len()==9&&declared_path(checkout)&&cwd==checkout&&basename(a[0])==Some("cargo")&&a[1]=="build"&&a[2]=="--locked"&&a[3]=="--manifest-path"&&a[4]==format!("{checkout}/xtask/Cargo.toml")&&a[5]=="--bin"&&a[6]=="wwn-shm-handshake"&&a[7]=="--target-dir"&&declared_path(a[8])
}
fn macho_executable(path:&Path,n:u64)->R<()>{
 let mut f=fs::File::open(path).map_err(|e|e.to_string())?;
 let mut h=[0u8;32];f.read_exact(&mut h).map_err(|e|e.to_string())?;
 let little=match &h[..4]{[0xcf,0xfa,0xed,0xfe]=>true,[0xfe,0xed,0xfa,0xcf]=>false,_=>return Err("Rust client must be a native 64-bit Mach-O artifact".into())};
 let word=|b:&[u8]|{let bytes=b.try_into().unwrap();if little{u32::from_le_bytes(bytes)}else{u32::from_be_bytes(bytes)}};
 require(matches!(word(&h[4..8]),0x01000007|0x0100000c)&&word(&h[12..16])==2&&word(&h[28..32])==0,"Rust client must be x86_64 or arm64 MH_EXECUTE with valid reserved header")?;
 let count=u64::from(word(&h[16..20]));let size=u64::from(word(&h[20..24]));
 require(count>0&&size>0&&count<=size/8&&size%8==0&&size<=n.saturating_sub(32)&&size<=16*1024*1024,"invalid Mach-O load command bounds")?;
 let mut remaining=size;
 for _ in 0..count{
  require(remaining>=8,"truncated Mach-O load command")?;
  let mut c=[0u8;8];f.read_exact(&mut c).map_err(|e|e.to_string())?;
  let len=u64::from(word(&c[4..8]));
  require(word(&c[..4])!=0&&len>=8&&len%8==0&&len<=remaining,"invalid Mach-O load command header")?;
  std::io::Seek::seek(&mut f,std::io::SeekFrom::Current((len-8) as i64)).map_err(|e|e.to_string())?;
  remaining-=len;
 }
 require(remaining==0,"Mach-O command count/size mismatch")
}
fn client_invocation(a:&[&str],mode:&str,socket:&str,out:&str,proof:&str)->bool{
 let Some(name)=basename(out) else{return false};
 a.len()==9&&declared_path(proof)&&a[0]==format!("{proof}/wwn-shm-handshake")&&a[1]=="--socket"&&a[2]==socket&&a[3]=="--sync-dir"&&a[4]==format!("{proof}/sync")&&a[5]=="--mode"&&a[6]==mode&&a[7]=="--out"&&name.ends_with(".json")&&declared_path(a[8])&&a[8]==format!("{proof}/{name}")
}
fn verify(product:&Path,exact:&Path,artifacts:&Path,r:&Value,all:&BTreeSet<String>)->R<Value>{
 require(r["schema"]==2&&r["classification"]=="apple_simulator_development_receipt"&&r["release_claim"]==false&&r["physical_device"]==false,"historical, incomplete or promoted Apple receipt; current locked Rust client schema 2 required")?;
 let target=string(&r["profile"]["target"])?;
 require(["ios","ipados"].contains(&target)&&all.contains(target),"unsupported Apple receipt target")?;
 require(r["profile"]["kind"]=="simulator"&&r["sdk"]["platform"]=="iPhoneSimulator","not an actual simulator profile declaration")?;
 for v in [&r["profile"]["model"],&r["profile"]["runtime"],&r["profile"]["udid"],&r["sdk"]["xcode_version"],&r["sdk"]["version"],&r["sdk"]["deployment_target"]]{nonempty(v)?;}
 let product_head=source_head(product)?;let exact_head=source_head(exact)?;
 require(r["source"]["product"]==product_head&&r["source"]["exact"]==exact_head,"receipt source differs from checked-out commits")?;
 let manifest=tracked(product,"exact3-integration.toml")?;
 let declared=exact_pin(&fs::read_to_string(&manifest).map_err(|e|e.to_string())?)?;
 require(declared==exact_head,"product declared Exact pin differs from actual checkout")?;
 require(r["source"]["integration_manifest_sha256"]==sha(&manifest)?,"integration manifest hash mismatch")?;
 for (key,path) in SOURCES{require(r["source"][format!("{key}_sha256")]==sha(&tracked(product,path)?)?,format!("tracked source hash mismatch: {key}"))?;}
 let checkout=nonempty(&r["source"]["execution_product_checkout"])?;
 require(declared_path(checkout),"invalid declared source checkout path")?;
 for (field,rel) in [("client_path","xtask/src/bin/wwn-shm-handshake.rs"),("client_manifest_path","xtask/Cargo.toml"),("client_lock_path","xtask/Cargo.lock")]{
  require(r["source"][field]==format!("{checkout}/{rel}"),"declared Rust source outside build checkout")?;
 }
 let commands=r["execution"].as_object().ok_or("missing actual execution receipts")?;
 let roles=BTreeSet::from(["build","install","runner","xcodebuild_test","client_build","client_full","client_restart"]);
 require(commands.keys().map(String::as_str).collect::<BTreeSet<_>>()==roles,"incomplete actual execution roles")?;
 for (role,c) in commands{
  require(c["expected_exit"]==0&&c["observed_exit"]==0,"runner or client did not exit successfully")?;
  let argv=arr(&c["argv"])?;require(!argv.is_empty()&&argv.iter().all(|x|x.as_str().is_some_and(|s|!s.is_empty())),"invalid actual command")?;
  let first=string(&argv[0])?.rsplit(['/', '\\']).next().unwrap_or("");
  let valid=match role.as_str(){"build"=>first=="cargo","install"=>first=="xcrun"&&argv.get(1)==Some(&json!("simctl"))&&argv.get(2)==Some(&json!("install")),"runner"=>first=="run_ios_xcuitest.sh"||(first=="bash"&&argv.get(1).and_then(Value::as_str).is_some_and(|x|x.ends_with("run_ios_xcuitest.sh"))),"xcodebuild_test"=>first=="xcodebuild"&&argv.iter().any(|a|a=="test"),"client_build"=>locked_client_build(&args(&c["argv"])?,checkout,nonempty(&c["cwd"])?),"client_full"|"client_restart"=>first=="wwn-shm-handshake",_=>false};
  require(valid,"unexpected runner command family")?;
 }
 let l=&r["lifecycle"];let first=nonempty(&l["first_socket"])?;let second=nonempty(&l["second_socket"])?;
 require(first!=second&&l["first_socket_before"]==true&&l["first_socket_after"]==false&&l["second_socket_before"]==true&&l["second_socket_after"]==false&&l["worker_cleanup"]==true,"missing distinct socket lifecycle and cleanup")?;
 let items=r["artifacts"].as_object().ok_or("missing raw artifacts")?;
 let mut required=BTreeSet::from(["app_bundle","xcresult","runner_log","client_build_log","client_executable","client_full","client_restart"]);
 required.extend(STAGES);
 require(items.keys().map(String::as_str).collect::<BTreeSet<_>>()==required,"missing or extra raw artifact role")?;
 let mut seen=BTreeSet::new();let mut verified=BTreeMap::new();let mut total=0;
 for (role,v) in items{
  let rel=string(&v["path"])?;require(seen.insert(rel),"duplicate artifact path")?;
  let f=safe_child(artifacts,rel)?;
  let (n,d)=bounded_hash(&f,MAX_FILE)?;
  total+=n;require(total<=MAX_TOTAL,"receipt artifact total exceeds bound")?;
  require(v["bytes"]==n&&v["sha256"]==d,"raw artifact size or hash mismatch")?;
  if STAGES.contains(&role.as_str()){
   require(rel.ends_with(".png"),"screenshot must be PNG")?;
   let mut header=[0u8;24];fs::File::open(&f).and_then(|mut f|f.read_exact(&mut header)).map_err(|e|e.to_string())?;
   require(&header[..8]==b"\x89PNG\r\n\x1a\n"&&&header[12..16]==b"IHDR"&&u32::from_be_bytes(header[16..20].try_into().unwrap())>0&&u32::from_be_bytes(header[20..24].try_into().unwrap())>0,"invalid PNG header")?;
  }
  if role=="app_bundle"||role=="xcresult"{require(rel.ends_with(".zip"),"app bundle and xcresult must be raw ZIP artifact files")?;let mut magic=[0;4];fs::File::open(&f).and_then(|mut f|f.read_exact(&mut magic)).map_err(|e|e.to_string())?;require(&magic==b"PK\x03\x04","invalid ZIP artifact header")?;}
  if role=="client_executable"{
   require(basename(rel)==Some("wwn-shm-handshake"),"unexpected Rust client executable filename")?;
   macho_executable(&f,n)?;
  }
  verified.insert(role.clone(),json!({"bytes":n,"sha256":d}));
 }
 require(commands["build"]["produced_app_sha256"]==items["app_bundle"]["sha256"]&&commands["install"]["installed_app_sha256"]==items["app_bundle"]["sha256"]&&commands["xcodebuild_test"]["tested_app_sha256"]==items["app_bundle"]["sha256"]&&commands["xcodebuild_test"]["produced_xcresult_sha256"]==items["xcresult"]["sha256"],"build/install/test app or xcresult artifact binding mismatch")?;
 require(commands["client_build"]["produced_client_sha256"]==items["client_executable"]["sha256"]&&commands["client_build"]["produced_build_log_sha256"]==items["client_build_log"]["sha256"],"locked Rust build output binding mismatch")?;
 let full_args=args(&commands["client_full"]["argv"])?;let restart_args=args(&commands["client_restart"]["argv"])?;
 let proof=nonempty(&commands["runner"]["owned_proof_dir"])?;
 require(client_invocation(&full_args,"full",first,string(&items["client_full"]["path"])?,proof)&&client_invocation(&restart_args,"restart",second,string(&items["client_restart"]["path"])?,proof)&&full_args[0]==restart_args[0]&&full_args[4]==restart_args[4]&&full_args[8]!=restart_args[8],"Rust client command mode, socket, executable, sync directory or output mismatch")?;
 require(commands["client_full"]["executed_client_sha256"]==items["client_executable"]["sha256"]&&commands["client_restart"]["executed_client_sha256"]==items["client_executable"]["sha256"],"Rust client process executable binding mismatch")?;
 require(commands["client_full"]["produced_receipt_sha256"]==items["client_full"]["sha256"]&&commands["client_restart"]["produced_receipt_sha256"]==items["client_restart"]["sha256"],"client process output binding mismatch")?;
 let full=bounded_json(&safe_child(artifacts,string(&items["client_full"]["path"])?)?)?;
 let restart=bounded_json(&safe_child(artifacts,string(&items["client_restart"]["path"])?)?)?;
 check_client(&full,"full",first,&[("red_initial",[235,52,52]),("green_after_touch",[40,200,90]),("blue_after_rotate",[45,110,245])])?;
 check_client(&restart,"restart",second,&[("purple_restart",[165,75,225])])?;
 let pixels=&r["reported_center_rgb"];
 for (stage,rgb) in [("red",[235,52,52]),("green_touch",[40,200,90]),("blue_rotated",[45,110,245]),("purple_restart",[165,75,225])]{require(pixels[stage]==json!(rgb),"reported causal screenshot color mismatch")?;}
 // Hash binding is not screenshot pixel decoding or independent XCUITest execution.
 Ok(json!({"schema":2,"kind":"apple_simulator_receipt_binding","status":"source_artifact_and_declared_execution_binding_verified","product":product_head,"exact":exact_head,"target":target,"artifacts":verified,"artifact_bytes":total,"release_claim":false,"physical_device":false,"independent_runtime_verified":false,"note":"This validates raw bytes and typed receipt structure, not the provenance or truth of a caller-authored receipt. No XCUITest execution, screenshot pixel decoding, physical or release promotion."}))
}

pub fn run(root:&Path,receipt:&Path,product:&Path,exact:&Path,artifacts:&Path)->R<Value>{
 let(reg,p,pol,l)=super::load(root)?;let all=super::validates(&reg,&p,&pol,&l)?;
 let mut out=verify(product,exact,artifacts,&bounded_json(receipt)?,&all)?;
 out["receipt_sha256"]=json!(bounded_hash(receipt,4*1024*1024)?.1);
 Ok(out)
}
#[cfg(test)]
mod tests{
 use super::*;
 struct Tmp(PathBuf);
 impl Drop for Tmp{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
 fn commit(root:&Path){
  git(root,&["init","-q"]).unwrap();git(root,&["add","."]).unwrap();
  git(root,&["-c","user.email=fixture@example.invalid","-c","user.name=fixture","-c","commit.gpgsign=false","commit","-qm","synthetic validator fixture"]).unwrap();
 }
 fn put(root:&Path,path:&str,body:&[u8]){
  let f=root.join(path);fs::create_dir_all(f.parent().unwrap()).unwrap();fs::write(f,body).unwrap();
 }
 fn item(root:&Path,path:&str)->Value{let(n,d)=bounded_hash(&root.join(path),MAX_FILE).unwrap();json!({"path":path,"bytes":n,"sha256":d})}
 fn synthetic_macho(little:bool,cpu:u32)->Vec<u8>{
  let mut b=if little{vec![0xcf,0xfa,0xed,0xfe]}else{vec![0xfe,0xed,0xfa,0xcf]};
  for w in [cpu,0,2,1,24,0,0,0x80000028,24,0,0,0,0]{
   b.extend(if little{u32::to_le_bytes(w)}else{u32::to_be_bytes(w)});
  }
  b
 }
 fn fixture()->(Tmp,Value,BTreeSet<String>){
  let dir=Tmp(env::temp_dir().join(format!("wwn-apple-admission-fixture-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())));
  let p=dir.0.join("product");let e=dir.0.join("exact");let a=dir.0.join("artifacts");
  fs::create_dir_all(&e).unwrap();put(&e,"fixture.txt",b"synthetic framework");commit(&e);
  let exact=source_head(&e).unwrap();
  for (_,path) in SOURCES{put(&p,path,b"synthetic receipt validator input");}
  put(&p,"exact3-integration.toml",format!("[framework]\npinned_commit = \"{exact}\"\n").as_bytes());commit(&p);
  let mut source=json!({"product":source_head(&p).unwrap(),"exact":exact,"integration_manifest_sha256":sha(&p.join("exact3-integration.toml")).unwrap()});
  let checkout="/private/tmp/fixture-product";
  source["execution_product_checkout"]=json!(checkout);
  for (field,rel) in [("client_path","xtask/src/bin/wwn-shm-handshake.rs"),("client_manifest_path","xtask/Cargo.toml"),("client_lock_path","xtask/Cargo.lock")]{source[field]=json!(format!("{checkout}/{rel}"));}
  for (key,path) in SOURCES{source[format!("{key}_sha256")]=json!(sha(&p.join(path)).unwrap());}
  put(&a,"app.zip",b"PK\x03\x04synthetic test-only archive");put(&a,"result.zip",b"PK\x03\x04synthetic test-only result");put(&a,"runner.log",b"synthetic binding fixture; no runtime proof");
  let client=|mode:&str,socket:&str,labels:&[(&str,[u64;3])]|{
   let frames:Vec<_>=labels.iter().enumerate().map(|(i,(label,rgb))|json!({"label":label,"rgb":rgb,"buffer_id":i+1,"w":32,"h":16,"ts":i as u64+1})).collect();
   let released:Vec<_>=labels.iter().enumerate().map(|(i,_)|json!({"buffer_id":i+1,"ts":i as u64+1})).collect();
   json!({"mode":mode,"socket":socket,"errors":[],"frames_sent":frames,"buffers_released":released,"saw_touch_down":true,"saw_touch_motion":true,"saw_touch_up":true,"saw_host_resize_configure":true,"configures":[{"w":32,"h":16}]})
  };
  put(&a,"full.json",&serde_json::to_vec(&client("full","socket-one",&[("red_initial",[235,52,52]),("green_after_touch",[40,200,90]),("blue_after_rotate",[45,110,245])])).unwrap());
  put(&a,"restart.json",&serde_json::to_vec(&client("restart","socket-two",&[("purple_restart",[165,75,225])])).unwrap());
  // Synthetic binary header and log bytes exercise binding only, not execution.
  put(&a,"wwn-shm-handshake",&synthetic_macho(true,0x0100000c));put(&a,"client-build.log",b"synthetic locked build");
  let mut artifacts=json!({"app_bundle":item(&a,"app.zip"),"xcresult":item(&a,"result.zip"),"runner_log":item(&a,"runner.log"),"client_build_log":item(&a,"client-build.log"),"client_executable":item(&a,"wwn-shm-handshake"),"client_full":item(&a,"full.json"),"client_restart":item(&a,"restart.json")});
  for stage in STAGES{let path=format!("{stage}.png");put(&a,&path,b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x01\x00\x00\x00\x01");artifacts[stage]=item(&a,&path);}
  let cmd=|args:Vec<&str>|json!({"argv":args,"expected_exit":0,"observed_exit":0});
  let mut r=json!({"schema":2,"classification":"apple_simulator_development_receipt","release_claim":false,"physical_device":false,"source":source,"profile":{"target":"ios","kind":"simulator","model":"synthetic fixture","runtime":"fixture","udid":"fixture"},"sdk":{"platform":"iPhoneSimulator","xcode_version":"fixture","version":"fixture","deployment_target":"fixture"},"execution":{"build":cmd(vec!["cargo","run"]),"install":cmd(vec!["xcrun","simctl","install"]),"runner":cmd(vec!["bash","scripts/run_ios_xcuitest.sh"]),"xcodebuild_test":cmd(vec!["xcodebuild","test"]),"client_build":cmd(vec!["cargo","build","--locked","--manifest-path","/private/tmp/fixture-product/xtask/Cargo.toml","--bin","wwn-shm-handshake","--target-dir","/private/tmp/fixture-target"]),"client_full":cmd(vec!["/private/tmp/fixture-proof/wwn-shm-handshake","--socket","socket-one","--sync-dir","/private/tmp/fixture-proof/sync","--mode","full","--out","/private/tmp/fixture-proof/full.json"]),"client_restart":cmd(vec!["/private/tmp/fixture-proof/wwn-shm-handshake","--socket","socket-two","--sync-dir","/private/tmp/fixture-proof/sync","--mode","restart","--out","/private/tmp/fixture-proof/restart.json"])},"lifecycle":{"first_socket":"socket-one","second_socket":"socket-two","first_socket_before":true,"first_socket_after":false,"second_socket_before":true,"second_socket_after":false,"worker_cleanup":true},"artifacts":artifacts,"reported_center_rgb":{"red":[235,52,52],"green_touch":[40,200,90],"blue_rotated":[45,110,245],"purple_restart":[165,75,225]}});
  r["execution"]["client_build"]["cwd"]=json!(checkout);
  r["execution"]["runner"]["owned_proof_dir"]=json!("/private/tmp/fixture-proof");
  for (role,key,artifact) in [("build","produced_app_sha256","app_bundle"),("install","installed_app_sha256","app_bundle"),("xcodebuild_test","tested_app_sha256","app_bundle"),("xcodebuild_test","produced_xcresult_sha256","xcresult"),("client_build","produced_client_sha256","client_executable"),("client_build","produced_build_log_sha256","client_build_log"),("client_full","executed_client_sha256","client_executable"),("client_restart","executed_client_sha256","client_executable"),("client_full","produced_receipt_sha256","client_full"),("client_restart","produced_receipt_sha256","client_restart")]{r["execution"][role][key]=r["artifacts"][artifact]["sha256"].clone();}
  (dir,r,BTreeSet::from(["ios".into(),"ipados".into()]))
 }
 #[test]fn binding_and_negative_fixture(){
  let(d,r,all)=fixture();let p=d.0.join("product");let e=d.0.join("exact");let a=d.0.join("artifacts");
  let check=|r:&Value|verify(&p,&e,&a,r,&all);
  let q=check(&r).unwrap();assert_eq!(q["release_claim"],false);assert_eq!(q["independent_runtime_verified"],false);
  for (path,value) in [("/classification",json!("historical_037")),("/source/exact",json!("0000000000000000000000000000000000000001")),("/execution/xcodebuild_test/observed_exit",json!(61)),("/execution/client_full/observed_exit",json!(1)),("/execution/runner/observed_exit",json!(1)),("/execution/build/produced_app_sha256",json!("wrong")),("/lifecycle/first_socket_after",json!(true)),("/lifecycle/second_socket",json!("socket-one")),("/physical_device",json!(true)),("/artifacts/red/sha256",json!("bad"))]{
   let mut b=r.clone();*b.pointer_mut(path).unwrap()=value;assert!(check(&b).is_err(),"{path}");
  }
  for (path,value) in [("/schema",json!(1)),("/source/client_lock_sha256",json!("bad")),("/source/client_manifest_sha256",json!("bad")),("/source/client_sha256",json!("bad")),("/execution/client_build/argv/2",json!("--offline")),("/execution/client_build/argv/6",json!("wrong")),("/execution/client_build/produced_client_sha256",json!("bad")),("/execution/client_build/produced_build_log_sha256",json!("bad")),("/execution/client_full/executed_client_sha256",json!("bad")),("/execution/client_restart/executed_client_sha256",json!("bad")),("/execution/client_full/argv/0",json!("legacy-client")),("/execution/client_full/argv/2",json!("socket-two")),("/execution/client_full/argv/6",json!("restart")),("/execution/client_full/argv/8",json!("wrong.json")),("/execution/client_restart/argv/4",json!("other-sync"))]{
   let mut b=r.clone();*b.pointer_mut(path).unwrap()=value;assert!(check(&b).is_err(),"{path}");
  }
  for (path,value) in [
   ("/source/execution_product_checkout",json!("/tmp/unrelated")),
   ("/source/client_path",json!("/tmp/unrelated/xtask/src/bin/wwn-shm-handshake.rs")),
   ("/source/client_lock_path",json!("/tmp/unrelated/xtask/Cargo.lock")),
   ("/source/client_manifest_path",json!("/tmp/unrelated/xtask/Cargo.toml")),
   ("/execution/client_build/cwd",json!("/tmp/unrelated")),
   ("/execution/client_build/argv/4",json!("/tmp/unrelated/xtask/Cargo.toml")),
   ("/execution/client_build/argv/8",json!("/tmp/../target")),
   ("/execution/runner/owned_proof_dir",json!("/tmp/unrelated")),
   ("/execution/client_full/argv/0",json!("/tmp/unrelated/wwn-shm-handshake")),
   ("/execution/client_restart/argv/8",json!("/tmp/unrelated/restart.json")),
   ("/execution/client_full/argv/8",json!("/private/tmp/fixture-proof/../full.json")),
  ]{let mut b=r.clone();*b.pointer_mut(path).unwrap()=value;assert!(check(&b).is_err(),"{path}");}
  // Even if both commands agree on a wrong location, the owned proof parent rejects them.
  for (index,value) in [(0,"/tmp/unrelated/wwn-shm-handshake"),(4,"/tmp/unrelated/sync")]{
   let mut b=r.clone();b["execution"]["client_full"]["argv"][index]=json!(value);b["execution"]["client_restart"]["argv"][index]=json!(value);assert!(check(&b).is_err());
  }
  let bin=a.join("wwn-shm-handshake");
  let mut good=synthetic_macho(true,0x0100000c);
  let rebind=|bytes:&[u8]|{put(&a,"wwn-shm-handshake",bytes);let mut b=r.clone();b["artifacts"]["client_executable"]=item(&a,"wwn-shm-handshake");let digest=b["artifacts"]["client_executable"]["sha256"].clone();for (role,key) in [("client_build","produced_client_sha256"),("client_full","executed_client_sha256"),("client_restart","executed_client_sha256")]{b["execution"][role][key]=digest.clone();}b};
  assert!(check(&rebind(&synthetic_macho(false,0x01000007))).is_ok());
  for (offset,value) in [(4,7u32),(12,1),(12,6),(16,0),(16,2),(20,0),(20,4096),(20,16),(28,1),(36,0)]{
   let mut bad=good.clone();bad[offset..offset+4].copy_from_slice(&value.to_le_bytes());assert!(check(&rebind(&bad)).is_err(),"Mach-O offset {offset} value {value}");
  }
  assert!(check(&rebind(&good[..31])).is_err());assert!(check(&rebind(&good[..55])).is_err());
  good=synthetic_macho(true,0x0100000c);put(&a,"wwn-shm-handshake",&good);assert!(macho_executable(&bin,good.len() as u64).is_ok());
  let mut b=r.clone();b["artifacts"].as_object_mut().unwrap().remove("client_executable");assert!(check(&b).is_err());
  let mut b=r.clone();b["artifacts"].as_object_mut().unwrap().remove("xcresult");assert!(check(&b).is_err());
  let mut b=r.clone();b["artifacts"]["red"]["path"]=b["artifacts"]["green_touch"]["path"].clone();assert!(check(&b).is_err());
  put(&a,"runner.log",b"tamper");assert!(check(&r).is_err());
  // Actual committed checkout mismatch, not only a mutated JSON claim.
  put(&a,"runner.log",b"synthetic binding fixture; no runtime proof");put(&p,"exact3-integration.toml",b"[framework]\npinned_commit = \"0000000000000000000000000000000000000001\"\n");commit(&p);
  let mut b=r.clone();b["source"]["product"]=json!(source_head(&p).unwrap());b["source"]["integration_manifest_sha256"]=json!(sha(&p.join("exact3-integration.toml")).unwrap());assert!(check(&b).is_err());
 }
 #[test]fn refuses_mutable_and_duplicate_manifest_pin(){
  assert!(exact_pin("[framework]\npinned_commit = \"main\"\n").is_err());
  assert!(exact_pin("[framework]\npinned_commit = \"0000000000000000000000000000000000000001\"\npinned_commit = \"0000000000000000000000000000000000000002\"\n").is_err());
 }
}
