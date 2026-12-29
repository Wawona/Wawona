mod apple_receipt;
mod shared_product;
mod convergence;
mod native_build;
mod build_graph;
use serde_json::{json, Value};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},env,fs,path::{Path,PathBuf},process::Command,time::Instant};
type R<T> = Result<T,String>;
fn fail<T>(s:impl Into<String>)->R<T>{Err(s.into())}
fn require(b:bool,s:impl Into<String>)->R<()> {if b{Ok(())}else{fail(s)}}
fn read(p:&Path)->R<Value>{serde_json::from_slice(&fs::read(p).map_err(|e|e.to_string())?).map_err(|e|e.to_string())}
fn string(v:&Value)->R<&str>{v.as_str().ok_or("expected string".into())}
fn arr(v:&Value)->R<&Vec<Value>>{v.as_array().ok_or("expected array".into())}
fn sha(p:&Path)->R<String>{Ok(format!("{:x}",Sha256::digest(fs::read(p).map_err(|e|e.to_string())?)))}
fn sha_format(s:&str)->bool{s.len()==40&&s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())}
fn safe_rel(s:&str)->bool{!s.is_empty()&&!s.contains('\\')&&!s.contains(':')&& !s.starts_with('/')&&s.trim_end_matches('/').split('/').all(|c|!c.is_empty()&&c!="."&&c!="..")}
fn safe_child(root:&Path,rel:&str)->R<PathBuf>{
 require(safe_rel(rel),"unsafe relative path")?;
 let base=root.canonicalize().map_err(|e|e.to_string())?;
 let f=root.join(rel).canonicalize().map_err(|e|e.to_string())?;
 require(f.starts_with(base),"path escaped root")?;Ok(f)
}
fn targets(platforms:&Value)->R<BTreeSet<String>>{
 let mut set=BTreeSet::new();
 for v in arr(&platforms["aliases"]["ALL_TARGETS"])?{require(set.insert(string(v)?.to_owned()),"duplicate ALL_TARGETS entry")?;}
 let mut declared=BTreeSet::new();
 for v in arr(&platforms["targets"])?{require(declared.insert(string(&v["id"])?.to_owned()),"duplicate target")?;}
 require(set==declared&&!set.is_empty(),"ALL_TARGETS drift")?;Ok(set)
}
fn validates(reg:&Value,platforms:&Value,policy:&Value,ledger:&Value)->R<BTreeSet<String>>{
 require(reg["schema"]==1&&policy["schema"]==1&&ledger["schema"]==1,"unsupported schema")?;
 require(reg["canonical"]==json!({"platforms":"platforms.json","policy":"docs/compliance/north-star-policy.json","ledger":"docs/compliance/north-star-evidence.json","north_star":"NORTH_STAR.md"}),"canonical paths changed")?;
 let all=targets(platforms)?;
 let profiles=policy["profiles"].as_object().ok_or("missing policy profiles")?;
 require(all==profiles.keys().cloned().collect(),"policy target drift")?;
 let gates:BTreeSet<_>=arr(&policy["gates"])?.iter().map(string).collect::<R<_>>()?;
 require(gates.len()==arr(&policy["gates"])?.len()&&!gates.is_empty(),"duplicate/empty policy gates")?;
 for profile in profiles.values(){for g in arr(&profile["release_gates"])?{require(gates.contains(string(g)?),"profile gate outside policy")?;}}
 let limits=&reg["limits"];
 require(limits["max_parallel"].as_u64()==Some(2)&&limits["max_planned_jobs"].as_u64()==Some(3)&&limits["timeout_minutes"].as_u64().is_some_and(|v|v<=65)&&limits["artifact_retention_days"].as_u64()==Some(7),"unbounded job limits")?;
 let runners:BTreeSet<_>=arr(&reg["runners"])?.iter().map(string).collect::<R<_>>()?;
 require(runners==BTreeSet::from(["ubuntu-24.04","macos-latest","windows-latest"]),"unsupported runner")?;
 let mut lane_ids=BTreeSet::new();let mut lane_targets=BTreeSet::new();
 for l in arr(&reg["lanes"])?{
  require(lane_ids.insert(string(&l["id"])?),"duplicate lane")?;
  let t=string(&l["target"])?;
  require(all.contains(t)&&lane_targets.insert(t.to_owned()),"unknown/duplicate target lane")?;
  require(l["status"]=="development_only"&&l["cost"]=="standard-public-runner","invalid lane promotion or cost")?;
  require(runners.contains(string(&l["runner"])?),"unsupported lane runner")?;
  require(l["repo"]=="Wawona/Wawona"&&l["pr"].as_u64().is_some_and(|n|n>0),"unapproved repository or PR")?;
  require(sha_format(string(&l["source"])?),"unpinned source")?;
  for k in ["exact","proof_source","proof_exact"]{if let Some(s)=l.get(k){require(sha_format(string(s)?),"unpinned evidence source")?;}}
  if let Some(w)=l.get("workflow"){let w=string(w)?;require(safe_rel(w)&&w.starts_with(".github/workflows/")&&w.ends_with(".yml"),"invalid workflow path")?;}
  else {require(l["kind"]=="local_native"&&safe_rel(string(&l["reference"])?),"lane needs workflow or native manual entry")?;}
  require(["local_native","browser_emulation","cross_compile","hosted_virtual","virtual_display","software_qpa","emulator_candidate"].contains(&string(&l["kind"])?),"unrecognized profile evidence kind")?;
  require(!string(&l["limitations"])?.is_empty(),"lane lacks limitations")?;
  for p in arr(&l["prefixes"])?{require(safe_rel(string(p)?),"invalid prefix")?;}
 }
 let planned=reg["planned_profiles"].as_object().ok_or("missing planned profiles")?;
 let mut coverage=lane_targets.clone();
 for (t,profiles) in planned{require(all.contains(t)&&coverage.insert(t.clone())&&!arr(profiles)?.is_empty(),"invalid or duplicate planned target/profile")?;}
 require(coverage==all,"missing target profile")?;
 for p in arr(&reg["shared_prefixes"])?{require(safe_rel(string(p)?),"invalid shared prefix")?;}
 for c in arr(&ledger["claims"])?{require(all.contains(string(&c["target"])?),"unknown ledger target")?;}
 Ok(all)
}
fn load(root:&Path)->R<(Value,Value,Value,Value)> {
 Ok((read(&root.join("verification/lab/registry.json"))?,read(&root.join("platforms.json"))?,read(&root.join("docs/compliance/north-star-policy.json"))?,read(&root.join("docs/compliance/north-star-evidence.json"))?))
}
fn prefix(path:&str,p:&str)->bool{if p.ends_with('/') {path.starts_with(p)}else{path==p || (p.ends_with('-')&&path.starts_with(p))}}
fn plan(reg:&Value,policy:&Value,all:&BTreeSet<String>,paths:&[String])->R<Value>{
 require(paths.len()<=4096&&paths.iter().all(|p|safe_rel(p)),"invalid changed-path input")?;
 // Unknown code changes are conservative, not silent skips; docs-only changes
 // are ignored except canonical policy/proof docs. No dispatch is performed.
 let mut shared=paths.is_empty();let mut matches=BTreeSet::new();
 let lanes=arr(&reg["lanes"])?;
 for p in paths{
  if arr(&reg["shared_prefixes"])?.iter().any(|v|prefix(p,v.as_str().unwrap_or(""))){shared=true;continue}
  let mut known=false;
  for l in lanes{if arr(&l["prefixes"])?.iter().any(|v|prefix(p,v.as_str().unwrap_or(""))){matches.insert(string(&l["id"])?.to_owned());known=true;}}
  if !known&&!p.starts_with("docs/")&&!p.ends_with(".md"){shared=true}
 }
 let mut report=Vec::new();let mut count=0;
 for t in all {
  let lane=lanes.iter().find(|l|l["target"]==*t);
  let affected=shared||lane.is_some_and(|l|matches.contains(l["id"].as_str().unwrap_or("")));
  let state=if !affected{"not_affected"}else if lane.is_none(){"blocked_no_driver"}else if count>=3{"deferred_budget"}else{count+=1;"planned_only"};
  let gates:BTreeMap<_,_>=arr(&policy["profiles"][t]["release_gates"])?.iter().map(|g|(g.as_str().unwrap_or(""),"not_run")).collect();
  report.push(json!({"target":t,"state":state,"lane":lane,"required_gates":gates,"release_claim":false}));
 }
 Ok(json!({"schema":1,"kind":"lab-plan","shared_change":shared,"changed_paths":paths,"scheduled_jobs":count,"max_parallel":2,"targets":report,"note":"planning only, no dispatch or support claims"}))
}
fn native_identity(root:&Path)->R<Value>{
 let out=Command::new("git").args(["rev-parse","HEAD"]).current_dir(root).output().map_err(|e|e.to_string())?;
 require(out.status.success(),"git checkout required")?;
 let source=String::from_utf8_lossy(&out.stdout).trim().to_owned();require(sha_format(&source),"invalid checkout source")?;
 let rustc=Command::new("rustc").arg("-Vv").output().map_err(|e|e.to_string())?;
 require(rustc.status.success(),"rustc identity unavailable")?;
 let (program,args):(&str,&[&str])=match env::consts::OS {"windows"=>("cmd",&["/C","ver"]),"macos"=>("sw_vers",&[]),_=>("uname",&["-sr"])};
 let kernel=Command::new(program).args(args).output().map_err(|e|e.to_string())?;require(kernel.status.success(),"native OS identity probe failed")?;
 if let Ok(expected)=env::var("WWN_LAB_EXPECTED_OS"){require(expected==env::consts::OS,"runner operating system mismatch")?;}
 Ok(json!({"source":source,"kernel_identity_command":std::iter::once(program).chain(args.iter().copied()).collect::<Vec<_>>(),"kernel_identity":String::from_utf8_lossy(&kernel.stdout).trim(),"os":env::consts::OS,"arch":env::consts::ARCH,"runner_kind":"hosted_or_local_host_not_physical_verified","rustc":String::from_utf8_lossy(&rustc.stdout).trim(),"run_id":env::var("GITHUB_RUN_ID").ok(),"run_attempt":env::var("GITHUB_RUN_ATTEMPT").ok(),"physical_device":false}))
}
fn artifact(out:&Path,name:&str)->R<Value>{let p=safe_child(out,name)?;Ok(json!({"path":name,"sha256":sha(&p)?,"bytes":fs::metadata(p).map_err(|e|e.to_string())?.len()}))}
fn exec_policy(root:&Path,out:&Path)->R<Value>{
 let (reg,p,pol,ledger)=load(root)?;validates(&reg,&p,&pol,&ledger)?;
 require(!out.exists(),"evidence directory already exists")?;fs::create_dir_all(out).map_err(|e|e.to_string())?;
 let profile=native_identity(root)?;
 let mut runs=Vec::new();let mut artifacts=Vec::new();
 for (name,cmd) in [("policy",vec!["run","--locked","--manifest-path","verification/north-star/Cargo.toml","--","."]),("tests",vec!["test","--locked","--manifest-path","verification/north-star/Cargo.toml"])]{
  let start=Instant::now();let output=Command::new("cargo").args(&cmd).current_dir(root).output().map_err(|e|e.to_string())?;
  let log=format!("{name}.log");let mut bytes=output.stdout;bytes.extend(output.stderr);
  fs::write(out.join(&log),bytes).map_err(|e|e.to_string())?;
  artifacts.push(artifact(out,&log)?);
  runs.push(json!({"command":std::iter::once("cargo").chain(cmd).collect::<Vec<_>>(),"expected_exit":0,"observed_exit":output.status.code(),"duration_ms":start.elapsed().as_millis(),"log":log}))
 }
 let pass=runs.iter().all(|r|r["observed_exit"]==0);
 let receipt=json!({"schema":1,"scope":"orchestration_policy_only","status":if pass{"verified"}else{"blocked"},"profile":profile,"policy_sha256":sha(&root.join("docs/compliance/north-star-policy.json"))?,"registry_sha256":sha(&root.join("verification/lab/registry.json"))?,"runs":runs,"artifacts":artifacts,"release_claim":false});
 fs::write(out.join("receipt.json"),serde_json::to_vec_pretty(&receipt).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 require(pass,"policy test failed; receipt saved")?;Ok(receipt)
}
fn verify_receipt(out:&Path)->R<Value>{
 let r=read(&out.join("receipt.json"))?;
 require(r["schema"]==1&&r["scope"]=="orchestration_policy_only"&&r["release_claim"]==false,"unsupported receipt scope")?;
 require(sha_format(string(&r["profile"]["source"])?),"invalid receipt pin")?;
 require(r["profile"]["physical_device"]==false,"unsupported physical identity")?;
 let mut seen=BTreeSet::new();
 for a in arr(&r["artifacts"])?{let name=string(&a["path"])?;require(seen.insert(name),"duplicate artifact")?;require(artifact(out,name)?==*a,"artifact hash/size mismatch")?;}
 require(seen==BTreeSet::from(["policy.log","tests.log"]),"incomplete artifacts")?;
 let runs=arr(&r["runs"])?;require(runs.len()==2,"incomplete runs")?;
 let passing=runs.iter().all(|v|v["expected_exit"]==0&&v["observed_exit"]==0);
 require((r["status"]=="verified"&&passing)||(r["status"]=="blocked"&&!passing),"inconsistent verdict")?;
 Ok(r)
}
fn discover(exact:&Path)->R<Value>{
 let pin=Command::new("git").args(["rev-parse","HEAD"]).current_dir(exact).output().map_err(|e|e.to_string())?;
 require(pin.status.success(),"Exact git checkout required")?;
 let source=String::from_utf8_lossy(&pin.stdout).trim().to_owned();require(sha_format(&source),"invalid Exact source")?;
 let tracked=Command::new("git").args(["ls-files","-z"]).current_dir(exact).output().map_err(|e|e.to_string())?;
 require(tracked.status.success(),"Exact inventory unavailable")?;
 let names=String::from_utf8(tracked.stdout).map_err(|e|e.to_string())?;
 let mut demos=Vec::new();let mut refs=BTreeSet::new();
 for f in names.split('\0').filter(|f|!f.is_empty()){
  if f.ends_with("/app.contract"){let p=safe_child(exact,f)?;demos.push(json!({"path":f,"sha256":sha(&p)?,"status":"not_run"}))}
  if f.starts_with("labs/") || f.contains("/lab/") || f.contains("/pairs/native/"){let prefix=f.split('/').take(3).collect::<Vec<_>>().join("/");refs.insert(prefix);}
  require(demos.len()<10000,"inventory exceeds bound")?;
 }
 require(!demos.is_empty(),"no Exact demos discovered")?;
 Ok(json!({"schema":1,"exact_source":source,"command":["git","ls-files","-z"],"contracts":demos,"reference_roots":refs,"complete_runtime_proof":false}))
}

fn hex_sha256(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit()&&!b.is_ascii_uppercase())}
fn verify_development(root:&Path,rel:&str,artifact_file:Option<(u64,&Path)>)->R<Value>{
 let (reg,p,pol,ledger)=load(root)?;validates(&reg,&p,&pol,&ledger)?;
 require(rel.starts_with("docs/evidence/lab-")&&rel.ends_with(".json"),"expected checked-in lab receipt path")?;
 let path=safe_child(root,rel)?;let r=read(&path)?;
 require(r["schema_version"]==1&&r["classification"]=="development_evidence"&&r["release_claim"]==false&&r["physical_device"]==false,"receipt cannot promote release or physical gate")?;
 let lane=arr(&reg["lanes"])?.iter().find(|x|x["id"]==r["lane"]).ok_or("unknown development lane")?;
 let source=&r["source"];
 require(source["wawona"]==lane["proof_source"]&&source["exact"]==lane["proof_exact"]&&source["product_pr"]==lane["pr"]&&source["workflow"]==lane["workflow"],"receipt source or workflow disagrees with pinned lane")?;
 for key in ["wawona","exact","shared_product","workflow_git_blob_sha1"]{require(sha_format(string(&source[key])?),"invalid receipt pin")?;}
 let run=r["workflow_run"].as_u64().filter(|n|*n>0).ok_or("invalid run identity")?;
 let mut audit=BTreeMap::new();
 for item in arr(&r["artifacts"])?{
  let id=item["id"].as_u64().filter(|n|*n>0).ok_or("invalid artifact identity")?;
  require(item["bytes"].as_u64().is_some_and(|n|n>0)&&hex_sha256(string(&item["sha256"])?),"invalid artifact size or SHA-256")?;
  require(audit.insert(id,item).is_none(),"duplicate artifact")?;
 }
 require(!audit.is_empty(),"missing artifacts")?;
 require(audit.keys().any(|id|lane["receipt"].as_str().is_some_and(|url|url==format!("https://github.com/Wawona/Wawona/actions/runs/{run}/artifacts/{id}"))),"pinned lane artifact does not match receipt")?;
 let mut jobs=BTreeSet::new();
 for j in arr(&r["workflow_job_results"])?{require(j["conclusion"]=="success"&&jobs.insert(string(&j["name"])?),"non-successful or duplicate run job")?;}
 require(!jobs.is_empty(),"missing execution job")?;
 require(!arr(&r["commands"])?.is_empty(),"missing actual command")?;
 require(!arr(&r["scope"]["limitations"])?.is_empty(),"missing proof limitations")?;
 let receipt_gates=r["gates"].as_object().ok_or("missing gate observations")?;
 require(!receipt_gates.is_empty()&&receipt_gates.get("physical_device").and_then(Value::as_str)==Some("not-run"),"physical scope must remain not-run")?;
 let checked=if let Some((id,f))=artifact_file{
  let a=audit.get(&id).ok_or("artifact id not in receipt")?;
  let len=fs::metadata(f).map_err(|e|e.to_string())?.len();
  require(len==a["bytes"].as_u64().unwrap()&&len<=128*1024*1024,"artifact size mismatch or exceeds 128 MiB bound")?;
  require(sha(f)?==string(&a["sha256"])?,"artifact SHA-256 mismatch")?;
  json!({"id":id,"sha256":a["sha256"],"bytes":len})
 }else{Value::Null};
 Ok(json!({"schema":1,"kind":"development_receipt_binding","lane":lane["id"],"status":"receipt_structure_and_registry_binding_verified","receipt_sha256":sha(&path)?,"source":source,"workflow_run":run,"artifact_bytes_verified":checked,"release_claim":false,"physical_device":false,"note":"Verification binds the checked-in observation to its immutable registry source. Without a supplied artifact only metadata is checked; successful runtime claims are observations from the referenced existing run, not re-executed by this command."}))
}

fn main()->Result<(),String>{
 let args:Vec<String>=env::args().collect();let root=Path::new(args.get(2).map(String::as_str).unwrap_or("."));
 let cmd=args.get(1).map(String::as_str).unwrap_or("validate");
 let value=match cmd{
  "validate"=>{let(r,p,pol,l)=load(root)?;let all=validates(&r,&p,&pol,&l)?;json!({"status":"valid","targets":all.len(),"policy_gates":arr(&pol["gates"])?.len(),"release_claim":false})}
  "verify-apple-receipt"=>{require(args.len()==7,"verify-apple-receipt ROOT RECEIPT PRODUCT_CHECKOUT EXACT_CHECKOUT ARTIFACT_ROOT")?;apple_receipt::run(root,Path::new(&args[3]),Path::new(&args[4]),Path::new(&args[5]),Path::new(&args[6]))?},
  "gate-shared-product"=>{require(args.len()==5,"gate-shared-product ROOT PRODUCT_CHECKOUT EXACT_CHECKOUT")?;shared_product::run(root,Path::new(&args[3]),Path::new(&args[4]))?},
  "converge"=>{require(args.len()<=4,"converge accepts ROOT and optional observed-head manifest")?;convergence::run(root,args.get(3).map(String::as_str))?},
  "plan"=>{let(r,p,pol,l)=load(root)?;let all=validates(&r,&p,&pol,&l)?;plan(&r,&pol,&all,&args[3..])?}
  "run-policy"=>exec_policy(root,Path::new(args.get(3).ok_or("evidence output required")?))?,
  "verify-receipt"=>verify_receipt(root)?,
  "discover"=>discover(root)?,
  "verify-development"=>{let rel=args.get(3).ok_or("receipt path required")?;let artifact=match args.len(){4=>None,6=>Some((args[4].parse::<u64>().map_err(|_|"invalid artifact id")?,Path::new(&args[5]))),_=>return fail("supply both artifact id and path or neither")};verify_development(root,rel,artifact)?},
  "bench-build"=>build_graph::bench(root)?,
  "bench-native"=>native_build::bench(root)?,
  _=>return fail("commands: validate ROOT | verify-apple-receipt ROOT RECEIPT PRODUCT_CHECKOUT EXACT_CHECKOUT ARTIFACT_ROOT | gate-shared-product ROOT PRODUCT_CHECKOUT EXACT_CHECKOUT | converge ROOT [OBSERVED_HEADS_JSON] | plan ROOT [paths...] | run-policy ROOT OUTPUT | verify-receipt OUTPUT | discover EXACT | verify-development ROOT RECEIPT [ARTIFACT_ID FILE] | bench-build OUTPUT | bench-native OUTPUT"),
 };
 println!("{}",serde_json::to_string_pretty(&value).map_err(|e|e.to_string())?);
 if cmd=="gate-shared-product"{require(value["status"]=="verified","shared product admission rejected; receipt printed")?;}Ok(())
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn unsafe_paths(){for p in ["../escape","/x","x/../y","C:x","x\\y","x//y"]{assert!(!safe_rel(p));}}
 #[test]fn prefixes(){assert!(prefix("src/core/x.rs","src/core/"));assert!(!prefix("src/corex","src/core/"));assert!(prefix("Cargo.toml","Cargo.toml"));}
 #[test]fn source_pins(){assert!(sha_format("0123456789abcdef0123456789abcdef01234567"));assert!(!sha_format("main"));}
 #[test]fn verified_product_lane_binding(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
 for receipt in ["docs/evidence/lab-002/web-lane.json","docs/evidence/lab-002/linux-lane.json","docs/evidence/lab-002/android-lane.json"]{
  let r=verify_development(&root,receipt,None).unwrap();
  assert_eq!(r["release_claim"],false);assert_eq!(r["artifact_bytes_verified"],Value::Null);
  assert!(verify_development(&root,receipt,Some((1,&root.join("README.md")))).is_err());
 }
 assert!(verify_development(&root,"../README.md",None).is_err());
 }
 #[test]fn real_manifest_negative_and_plans(){
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
 let(r,p,pol,l)=load(&root).unwrap();let all=validates(&r,&p,&pol,&l).unwrap();assert_eq!(all.len(),18);
 let mut bad=r.clone();bad["lanes"][0]["source"]=json!("HEAD");assert!(validates(&bad,&p,&pol,&l).is_err());
 let mut bad=r.clone();bad["planned_profiles"].as_object_mut().unwrap().remove("ios");assert!(validates(&bad,&p,&pol,&l).is_err());
 let mut bad=r.clone();bad["limits"]["max_planned_jobs"]=json!(100);assert!(validates(&bad,&p,&pol,&l).is_err());
 let q=plan(&r,&pol,&all,&["src/core/compositor.rs".into()]).unwrap();assert_eq!(q["scheduled_jobs"],3);assert!(q["targets"].as_array().unwrap().iter().any(|v|v["state"]=="deferred_budget"));
 let q=plan(&r,&pol,&all,&["docs/example.md".into()]).unwrap();assert_eq!(q["scheduled_jobs"],0);
 assert!(q["targets"].as_array().unwrap().iter().all(|v|v["release_claim"]==false));
 }
}
