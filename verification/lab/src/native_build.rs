// Explicit C/C++ compilation and link-driver fixture. It proves object reuse
// on this tiny workload; no claims of product-wide acceleration.
use super::*;
fn text(root:&Path,name:&str,content:&str)->R<()>{
 fs::write(root.join(name),content).map_err(|e|e.to_string())
}
fn execute(root:&Path,program:&str,args:&[String])->R<(u128,Vec<u8>)>{
 let start=Instant::now();let o=Command::new(program).args(args).current_dir(root).output().map_err(|e|e.to_string())?;
 require(o.status.success(),format!("{program}: {}",String::from_utf8_lossy(&o.stderr)))?;
 Ok((start.elapsed().as_millis(),o.stdout))
}
fn key(root:&Path,compiler:&str,version:&str,args:&[String],inputs:&[&str])->R<String>{
 let mut fields=vec![compiler.to_owned(),version.to_owned(),env::consts::OS.into(),env::consts::ARCH.into()];fields.extend(args.iter().cloned());
 for input in inputs {fields.push(input.to_string());fields.push(sha(&root.join(input))?);}
 Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&fields).map_err(|e|e.to_string())?)))
}
struct Graph { objects:BTreeMap<String,(String,String)>, link:Option<(String,String)> }
impl Graph {
 fn stage(&mut self,root:&Path,stage:&str,flag:&str,abi:&str,versions:&[String;2],names:&[&str;2],want:u32,want_compile:&[&str],want_link:bool)->R<Value>{
 let files=[("leaf","leaf.c",names[0],0,vec!["leaf.c","api.h"]),("sibling","sibling.cpp",names[1],1,vec!["sibling.cpp"]),("main","main.cpp",names[1],1,vec!["main.cpp","api.h"])];
 let mut rows=Vec::new();let mut compiled=BTreeSet::new();let mut hashes=Vec::new();
 for (name,src,cc,v,inputs) in files{
  let obj=format!("{name}.o");let mut args=vec!["-c".into(),src.into(),"-o".into(),obj.clone(),flag.into()];
  // Synthetic fixture: COFF object timestamps otherwise vary with wall clock.
  // Keep the exact supplied compiler flags in cache identity and receipts.
  if cfg!(target_env="msvc"){args.extend(["-mno-incremental-linker-compatible".into(),"-Werror=unused-command-line-argument".into()]);}
  let k=key(root,cc,&versions[v],&args,&inputs)?;
  let previous=self.objects.get(name);
  let reused=previous.is_some_and(|(old,h)|old==&k&&sha(&root.join(&obj)).ok().as_ref()==Some(h));
  let ms=if reused{None}else{compiled.insert(name);Some(execute(root,cc,&args)?.0)};
  let digest=sha(&root.join(&obj))?;
  self.objects.insert(name.into(),(k.clone(),digest.clone()));hashes.push(digest.clone());
  rows.push(json!({"name":name,"compiler":cc,"command":args,"input_key":k,"sha256":digest,"reused":reused,"compile_driver_wall_ms":ms}));
 }
 require(compiled==want_compile.iter().copied().collect(),format!("{stage}: unexpected compilation {compiled:?}"))?;
 let binary=if env::consts::OS=="windows"{"app.exe"}else{"app"};
 let mut args=vec!["leaf.o".into(),"sibling.o".into(),"main.o".into(),"-o".into(),binary.into(),flag.into()];
 if cfg!(target_env="msvc"){args.push("-Wl,/Brepro".into());}
 // The Xcode linker deterministic mode keeps the required Mach-O UUID and signature.
 // Synthetic fixture only; do not alter any product link invocation.
 if cfg!(target_os="macos"){args.push("-Wl,-reproducible".into());}
 let link_key=format!("{:x}",Sha256::digest(serde_json::to_vec(&(abi,versions,&args,&hashes)).map_err(|e|e.to_string())?));
 let link_reused=self.link.as_ref().is_some_and(|(k,h)|k==&link_key&&sha(&root.join(binary)).ok().as_ref()==Some(h));
 require(link_reused!=want_link,format!("{stage}: unexpected link reuse"))?;
 let link_ms=if link_reused{None}else{Some(execute(root,names[1],&args)?.0)};
 let digest=sha(&root.join(binary))?;self.link=Some((link_key.clone(),digest.clone()));
 let signature_check=if cfg!(target_os="macos"){
  let c=Command::new("codesign").args(["--verify","--strict",binary]).current_dir(root).output().map_err(|e|e.to_string())?;
  Some(c)
 }else{None};
 let o=Command::new(root.join(binary)).current_dir(root).output().map_err(|e|e.to_string())?;
 let stdout=String::from_utf8_lossy(&o.stdout).trim().to_owned();
 if !o.status.success()||stdout!=want.to_string()||signature_check.as_ref().is_some_and(|c|!c.status.success()){
  let dir=root.parent().ok_or("missing proof directory")?.join("repro-mismatch");fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
  let raw=fixture_bytes(&root.join(binary))?;fs::write(dir.join(format!("failed-{stage}-{binary}")),&raw).map_err(|e|e.to_string())?;
  let diag=json!({"stage":stage,"link_command":args,"runtime_status":o.status.to_string(),"runtime_exit":o.status.code(),"codesign_exit":signature_check.as_ref().and_then(|c|c.status.code()),"codesign_stderr":signature_check.as_ref().map(|c|String::from_utf8_lossy(&c.stderr[..c.stderr.len().min(8192)]).into_owned()),"expected_stdout":want.to_string(),"actual_stdout":stdout,"stderr":String::from_utf8_lossy(&o.stderr[..o.stderr.len().min(8192)]),"sha256":digest,"metadata":binary_metadata(&raw)});
  fs::write(dir.join(format!("failed-{stage}.json")),serde_json::to_vec_pretty(&diag).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
  return fail(format!("{stage}: executable status {}; codesign {:?}; stdout {:?}",o.status,signature_check.as_ref().map(|c|c.status),stdout));
 }
 Ok(json!({"stage":stage,"objects":rows,"link_driver":names[1],"link_command":args,"link_key":link_key,"link_reused":link_reused,"link_driver_wall_ms":link_ms,"executable_sha256":digest,"expected_stdout":want.to_string(),"actual_stdout":stdout,"runtime_exit":o.status.code(),"codesign_exit":signature_check.as_ref().and_then(|c|c.status.code())}))
 }
}
// Read-only structural metadata for the tiny actual fixture; never normalize bytes.
fn binary_metadata(bytes:&[u8])->Value{
 fn u32le(b:&[u8],i:usize)->Option<u32>{Some(u32::from_le_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?))}
 let hex=|b:&[u8]|b.iter().map(|x|format!("{x:02x}")).collect::<String>();
 if bytes.starts_with(b"MZ"){
  if let Some(pe)=u32le(bytes,0x3c).map(|n|n as usize){
   if bytes.get(pe..pe.saturating_add(4))==Some(b"PE\0\0"){return json!({"format":"PE","coff_timestamp":u32le(bytes,pe+8)});}
  }
 }
 if bytes.starts_with(&[0xcf,0xfa,0xed,0xfe]){
  let mut off=32usize;let mut uuid=Value::Null;let mut signature=Value::Null;
  for _ in 0..u32le(bytes,16).unwrap_or(0).min(4096){
   let Some(cmd)=u32le(bytes,off)else{break};let Some(size)=u32le(bytes,off+4).map(|x|x as usize)else{break};
   if size<8||off.checked_add(size).is_none_or(|end|end>bytes.len()){break}
   if cmd==0x1b&&size>=24{uuid=json!(hex(&bytes[off+8..off+24]));}
   if cmd==0x1d&&size>=16{
    let at=u32le(bytes,off+8).unwrap_or(0) as usize;let len=u32le(bytes,off+12).unwrap_or(0) as usize;
    if let Some(raw)=at.checked_add(len).and_then(|end|bytes.get(at..end)){
     signature=json!({"offset":at,"size":len,"sha256":format!("{:x}",Sha256::digest(raw))});
    }
   }
   off+=size;
  }
  return json!({"format":"Mach-O64LE","lc_uuid":uuid,"lc_code_signature":signature});
 }
 if bytes.len()>=20&&matches!(&bytes[..2], [0x64,0x86]|[0x4c,0x01]|[0x64,0xaa]){
  return json!({"format":"COFF","timestamp":u32le(bytes,4)});
 }
 json!({"format":"unclassified"})
}
fn fixture_bytes(path:&Path)->R<Vec<u8>>{
 require(fs::metadata(path).map_err(|e|e.to_string())?.len()<=8*1024*1024,"fixture diagnostic exceeds 8 MiB per file")?;
 fs::read(path).map_err(|e|e.to_string())
}
fn differences(out:&Path,before:&BTreeMap<String,Vec<u8>>,work:&Path)->R<Value>{
 let mut rows=Vec::new();
 for (name,first) in before{
  let repeat=fixture_bytes(&work.join(name))?;
  if first==&repeat{continue}
  let count=first.iter().zip(&repeat).filter(|(a,b)|a!=b).count()+first.len().abs_diff(repeat.len());
  let offset=first.iter().zip(&repeat).position(|(a,b)|a!=b).unwrap_or(first.len().min(repeat.len()));
  let dir=out.join("repro-mismatch");fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
  fs::write(dir.join(format!("before-{name}")),first).map_err(|e|e.to_string())?;
  fs::write(dir.join(format!("after-{name}")),&repeat).map_err(|e|e.to_string())?;
  rows.push(json!({"file":name,"first_bytes":first.len(),"repeat_bytes":repeat.len(),"different_positions":count,"first_difference_offset":offset,"first_sha256":format!("{:x}",Sha256::digest(first)),"repeat_sha256":format!("{:x}",Sha256::digest(&repeat)),"first_metadata":binary_metadata(first),"repeat_metadata":binary_metadata(&repeat)}));
 }
 Ok(json!(rows))
}
pub fn bench(out:&Path)->R<Value>{
 require(!out.exists(),"native benchmark output exists")?;fs::create_dir_all(out).map_err(|e|e.to_string())?;
 let out=out.canonicalize().map_err(|e|e.to_string())?;
 let work=out.join("fixture");fs::create_dir(&work).map_err(|e|e.to_string())?;
 let names=if Command::new("clang").arg("--version").output().is_ok_and(|o|o.status.success()) && Command::new("clang++").arg("--version").output().is_ok_and(|o|o.status.success()){["clang","clang++"]}else{["cc","c++"]};
 let ver=names.map(|p|execute(&work,p,&["--version".into()]).map(|(_,o)|String::from_utf8_lossy(&o).trim().to_owned()));
 let [c,cpp]=ver;let versions=[c?,cpp?];
 text(&work,"api.h","#define OFFSET 3\n")?;
 text(&work,"leaf.c","#include \"api.h\"\nint leaf(void){return 1+OFFSET;}\n")?;
 text(&work,"sibling.cpp","extern \"C\" int sibling(){return 10;}\n")?;
 text(&work,"main.cpp","#include <stdio.h>\n#include \"api.h\"\nextern \"C\" int leaf();extern \"C\" int sibling();int main(){printf(\"%d\\n\",leaf()+sibling()+OFFSET);}\n")?;
 let mut g=Graph{objects:BTreeMap::new(),link:None};let mut rows=Vec::new();
 let all=["leaf","sibling","main"];
 rows.push(g.stage(&work,"cold","-O2","default",&versions,&names,17,&all,true)?);
 rows.push(g.stage(&work,"no-op","-O2","default",&versions,&names,17,&[],false)?);
 text(&work,"leaf.c","#include \"api.h\"\nint leaf(void){return 2+OFFSET;}\n")?;
 rows.push(g.stage(&work,"leaf-source","-O2","default",&versions,&names,18,&["leaf"],true)?);
 text(&work,"api.h","#define OFFSET 4\n")?;
 rows.push(g.stage(&work,"header","-O2","default",&versions,&names,20,&["leaf","main"],true)?);
 rows.push(g.stage(&work,"compiler-flag","-O0","default",&versions,&names,20,&all,true)?);
 rows.push(g.stage(&work,"flag-no-op","-O0","default",&versions,&names,20,&[],false)?);
 // Negative cache test: tampered sibling object must recompile, never link corrupt bytes.
 fs::write(work.join("sibling.o"),b"corrupt").map_err(|e|e.to_string())?;
 // Restored object may be byte identical, so no link is needed if link inputs
 // are again identical and old executable remains verified. Test the object
 // invalidation and deliberately tamper executable to require relinking.
 fs::write(work.join(if env::consts::OS=="windows"{"app.exe"}else{"app"}),b"corrupt").map_err(|e|e.to_string())?;
 rows.push(g.stage(&work,"tampered-cache","-O0","default",&versions,&names,20,&["sibling"],true)?);
 // A separate clean graph re-compiles every object and links again. The
 // actual executable and object hashes (not post-processed outputs) must agree.
 let mut before=BTreeMap::new();
 for p in ["leaf.o","sibling.o","main.o",if env::consts::OS=="windows"{"app.exe"}else{"app"}]{before.insert(p.to_owned(),fixture_bytes(&work.join(p))?);fs::remove_file(work.join(p)).map_err(|e|e.to_string())?;}
 let mut clean=Graph{objects:BTreeMap::new(),link:None};
 rows.push(clean.stage(&work,"clean-repeat","-O0","default",&versions,&names,20,&all,true)?);
 let reproducible=rows[6]["executable_sha256"]==rows[7]["executable_sha256"]&&rows[6]["objects"].as_array().unwrap().iter().zip(rows[7]["objects"].as_array().unwrap()).all(|(a,b)|a["sha256"]==b["sha256"]);
 for pair in [(0,1),(1,2),(2,3)]{
  let sibling=|i:usize| rows[i]["objects"][1]["sha256"].clone();require(sibling(pair.0)==sibling(pair.1),"unchanged sibling object changed")?;
 }
 let mismatch=differences(&out,&before,&work)?;
 let mut effective=BTreeMap::new();
 for p in before.keys(){effective.insert(p.clone(),binary_metadata(&fixture_bytes(&work.join(p))?));}
 let metadata_verified=if cfg!(target_os="macos"){
  effective["app"]["format"]=="Mach-O64LE"&&effective["app"]["lc_uuid"].as_str().is_some_and(|x|x.len()==32&&x.chars().any(|c|c!='0'))&&(!cfg!(target_arch="aarch64")||effective["app"]["lc_code_signature"]["size"].as_u64().is_some_and(|size|size>0))
 }else if cfg!(target_env="msvc"){["leaf.o","sibling.o","main.o"].iter().all(|p|effective[*p]["format"]=="COFF"&&effective[*p]["timestamp"]==0)}else{true};
 require(reproducible==arr(&mismatch)?.is_empty(),"diagnostic mismatch disagrees with stage hashes")?;
 let r=json!({"schema":1,"kind":"native-c-cpp-compile-link-fixture","scope":"synthetic_not_product_benchmark","reproducibility_configuration":if cfg!(target_os="macos"){"fixture-only Apple linker reproducible mode; UUID and signature preserved"}else if cfg!(target_env="msvc"){"compile nonincremental COFF; link Brepro"}else{"native toolchain defaults"},"effective_metadata":effective,"configuration_verified":metadata_verified,"status":if reproducible&&metadata_verified{"verified"}else{"failed_reproducibility"},"graph_status":"verified","raw_reproducibility_mismatch":mismatch,"os":env::consts::OS,"arch":env::consts::ARCH,"compiler_versions":versions,"reproducible_object_and_binary_hash":reproducible,"reproducibility_status":if reproducible&&metadata_verified{"verified"}else{"failed"},"stages":rows,"note":"Compiler driver -c and separate linker driver commands measured wall time. Object hashes and actual binary output checked. Cache fixture is not a production cache or actual linker-internals instrumentation."});
 fs::write(out.join("native-build-receipt.json"),serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 fs::remove_dir_all(work).map_err(|e|e.to_string())?;
 require(reproducible&&metadata_verified,"native C/C++ clean-repeat hash or configured metadata gate failed; raw diagnostics and receipt preserved")?;
 Ok(r)
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn metadata_bounds(){
  let mut coff=[0u8;20];coff[..2].copy_from_slice(&[0x64,0x86]);coff[4..8].copy_from_slice(&123u32.to_le_bytes());assert_eq!(binary_metadata(&coff)["timestamp"],123);
  let mut macho=[0u8;56];macho[..4].copy_from_slice(&[0xcf,0xfa,0xed,0xfe]);macho[16..20].copy_from_slice(&1u32.to_le_bytes());macho[32..36].copy_from_slice(&0x1bu32.to_le_bytes());macho[36..40].copy_from_slice(&24u32.to_le_bytes());macho[40..56].fill(1);assert_eq!(binary_metadata(&macho)["lc_uuid"],"01010101010101010101010101010101");
  assert_eq!(binary_metadata(b"short")["format"],"unclassified");
 }
}
