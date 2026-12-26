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
  let obj=format!("{name}.o");let args=vec!["-c".into(),src.into(),"-o".into(),obj.clone(),flag.into()];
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
 let link_key=format!("{:x}",Sha256::digest(serde_json::to_vec(&(abi,versions,&args,&hashes)).map_err(|e|e.to_string())?));
 let link_reused=self.link.as_ref().is_some_and(|(k,h)|k==&link_key&&sha(&root.join(binary)).ok().as_ref()==Some(h));
 require(link_reused!=want_link,format!("{stage}: unexpected link reuse"))?;
 let link_ms=if link_reused{None}else{Some(execute(root,names[1],&args)?.0)};
 let digest=sha(&root.join(binary))?;self.link=Some((link_key.clone(),digest.clone()));
 let o=Command::new(root.join(binary)).current_dir(root).output().map_err(|e|e.to_string())?;
 let stdout=String::from_utf8_lossy(&o.stdout).trim().to_owned();require(o.status.success()&&stdout==want.to_string(),format!("{stage}: stale executable"))?;
 Ok(json!({"stage":stage,"objects":rows,"link_driver":names[1],"link_command":args,"link_key":link_key,"link_reused":link_reused,"link_driver_wall_ms":link_ms,"executable_sha256":digest,"expected_stdout":want.to_string(),"actual_stdout":stdout,"runtime_exit":o.status.code()}))
 }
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
 for p in ["leaf.o","sibling.o","main.o",if env::consts::OS=="windows"{"app.exe"}else{"app"}]{fs::remove_file(work.join(p)).map_err(|e|e.to_string())?;}
 let mut clean=Graph{objects:BTreeMap::new(),link:None};
 rows.push(clean.stage(&work,"clean-repeat","-O0","default",&versions,&names,20,&all,true)?);
 let reproducible=rows[6]["executable_sha256"]==rows[7]["executable_sha256"]&&rows[6]["objects"].as_array().unwrap().iter().zip(rows[7]["objects"].as_array().unwrap()).all(|(a,b)|a["sha256"]==b["sha256"]);
 for pair in [(0,1),(1,2),(2,3)]{
  let sibling=|i:usize| rows[i]["objects"][1]["sha256"].clone();require(sibling(pair.0)==sibling(pair.1),"unchanged sibling object changed")?;
 }
 let r=json!({"schema":1,"kind":"native-c-cpp-compile-link-fixture","scope":"synthetic_not_product_benchmark","status":"verified","os":env::consts::OS,"arch":env::consts::ARCH,"compiler_versions":versions,"reproducible_object_and_binary_hash":reproducible,"reproducibility_status":if reproducible{"verified"}else{"failed"},"stages":rows,"note":"Compiler driver -c and separate linker driver commands measured wall time. Object hashes and actual binary output checked. Cache fixture is not a production cache or actual linker-internals instrumentation."});
 fs::write(out.join("native-build-receipt.json"),serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 fs::remove_dir_all(work).map_err(|e|e.to_string())?;
 Ok(r)
}
