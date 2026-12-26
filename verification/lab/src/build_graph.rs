use super::*;
fn write(root:&Path,p:&str,s:&str)->R<()> {
 let f=root.join(p);fs::create_dir_all(f.parent().ok_or("missing parent")?).map_err(|e|e.to_string())?;
 fs::write(f,s).map_err(|e|e.to_string())
}
fn fixture(root:&Path)->R<()>{
 write(root,"Cargo.toml","[workspace]\nresolver=\"2\"\nmembers=[\"leaf\",\"sibling\",\"consumer\"]\n")?;
 write(root,"leaf/Cargo.toml","[package]\nname=\"lab-leaf\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")?;
 write(root,"sibling/Cargo.toml","[package]\nname=\"lab-sibling\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")?;
 write(root,"consumer/Cargo.toml","[package]\nname=\"lab-consumer\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[dependencies]\nlab-leaf={path=\"../leaf\"}\nlab-sibling={path=\"../sibling\"}\n")?;
 write(root,"leaf/build.rs",r#"fn main(){
 println!("cargo:rerun-if-changed=generated.txt");
 println!("cargo:rerun-if-env-changed=LAB_OFFSET");
 let value: u32=std::fs::read_to_string("generated.txt").unwrap().trim().parse().unwrap();
 let offset:u32=std::env::var("LAB_OFFSET").unwrap_or("0".into()).parse().unwrap();
 std::fs::write(std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("generated.rs"),format!("pub const GENERATED:u32={};",value+offset)).unwrap();
}"#)?;
 write(root,"leaf/generated.txt","3\n")?;
 write(root,"leaf/src/lib.rs","include!(concat!(env!(\"OUT_DIR\"),\"/generated.rs\"));\npub fn value()->u32{1+GENERATED}\n")?;
 write(root,"sibling/src/lib.rs","pub fn value()->u32{10}\n")?;
 write(root,"consumer/src/main.rs","fn main(){println!(\"{}\",lab_leaf::value()+lab_sibling::value());}\n")?;
 let o=Command::new("cargo").args(["generate-lockfile","--offline"]).current_dir(root).output().map_err(|e|e.to_string())?;
 require(o.status.success(),"fixture lock failed")
}
fn pe_timestamp(path:&Path)->R<Value>{
 if !cfg!(windows){return Ok(Value::Null);}
 let bytes=fs::read(path).map_err(|e|e.to_string())?;
 require(bytes.get(..2)==Some(b"MZ"),"missing PE DOS signature")?;
 let offset=u32::from_le_bytes(bytes.get(0x3c..0x40).ok_or("missing PE offset")?.try_into().unwrap()) as usize;
 let sig_end=offset.checked_add(4).ok_or("PE offset overflow")?;
 require(bytes.get(offset..sig_end)==Some(b"PE\x00\x00"),"missing PE signature")?;
 let end=offset.checked_add(12).ok_or("PE timestamp overflow")?;
 let start=end-4;
 Ok(json!(u32::from_le_bytes(bytes.get(start..end).ok_or("missing PE timestamp")?.try_into().unwrap())))
}
fn build(root:&Path,target:&Path,name:&str,flags:&str,offset:&str,expect:u32,expected_fresh:&[&str],receipt_out:&Path)->R<Value>{
 // Rust upstream reproducibility tests use /Brepro on Windows MSVC. Do not
 // alter binary bytes after linking; the produced executable itself is hashed.
 let flags=if cfg!(target_env="msvc"){format!("-C link-arg=/Brepro {flags}")}else{flags.to_owned()};
 let args=["build","--offline","--locked","--release","--message-format=json","-p","lab-consumer","--target-dir"];
 let start=Instant::now();
 let o=Command::new("cargo").args(args).arg(target).env("RUSTFLAGS",&flags).env("LAB_OFFSET",offset).env("CARGO_INCREMENTAL","0").current_dir(root).output().map_err(|e|e.to_string())?;
 let elapsed=start.elapsed().as_millis();
 fs::write(receipt_out.join(format!("{name}.jsonl")),&o.stdout).map_err(|e|e.to_string())?;
 fs::write(receipt_out.join(format!("{name}.log")),&o.stderr).map_err(|e|e.to_string())?;
 require(o.status.success(),format!("{name}: cargo failed"))?;
 let mut units=BTreeMap::new();let mut exe=None;
 let out=String::from_utf8(o.stdout).map_err(|e|e.to_string())?;
 for line in out.lines(){
  let v:Value=serde_json::from_str(line).map_err(|e|e.to_string())?;
  if v["reason"]!="compiler-artifact"{continue}
  let n=string(&v["target"]["name"])?;
  if ["lab_consumer","lab-consumer","lab_leaf","lab_sibling"].contains(&n){
   let name=n.replace('_',"-");units.insert(name,v["fresh"].as_bool().ok_or("missing Cargo freshness")?);
  }
  if let Some(p)=v["executable"].as_str(){exe=Some(PathBuf::from(p));}
 }
 require(units.len()==3,"missing crate artifact evidence")?;
 let fresh:BTreeSet<_>=units.iter().filter_map(|(k,v)|(*v).then_some(k.as_str())).collect();
 require(fresh==expected_fresh.iter().copied().collect(),format!("{name}: unexpected Cargo freshness {units:?}"))?;
 let exe=exe.ok_or("no actual linked executable")?;
 let result=Command::new(&exe).output().map_err(|e|e.to_string())?;
 let output=String::from_utf8_lossy(&result.stdout).trim().to_owned();
 require(result.status.success()&&output==expect.to_string(),format!("{name}: stale or incorrect executable"))?;
 Ok(json!({"stage":name,"cargo_args":args,"target_dir_kind":"isolated_fixture_cache","rustflags":flags,"build_script_env_offset":offset,"elapsed_ms":elapsed,"compiler_artifacts_fresh":units,"exit":0,"linked_executable_sha256":sha(&exe)?,"pe_coff_timestamp":pe_timestamp(&exe)?,"runtime_exit":result.status.code(),"expected_stdout":expect.to_string(),"actual_stdout":output,"artifacts":[artifact(receipt_out,&format!("{name}.jsonl"))?,artifact(receipt_out,&format!("{name}.log"))?]}))
}

fn same_mtime_probe(out:&Path)->R<Value>{
 let target=out.join("mtime-cache");
 let stamp=std::time::UNIX_EPOCH+std::time::Duration::from_secs(1735689600);
 let roots=[out.join("mtime-a"),out.join("mtime-b")];
 for (root,text) in roots.iter().zip(["source-A","source-B"]){
  write(root,"Cargo.toml","[package]\nname=\"lab-mtime-fixture\"\nversion=\"0.1.0\"\nedition=\"2021\"\n[workspace]\n")?;
  write(root,"src/main.rs",&format!("fn main(){{println!(\"{text}\");}}\n"))?;
  let lock=Command::new("cargo").args(["generate-lockfile","--offline"]).current_dir(root).output().map_err(|e|e.to_string())?;
  require(lock.status.success(),format!("mtime fixture lock failed: {}",String::from_utf8_lossy(&lock.stderr)))?;
  for name in ["Cargo.toml","Cargo.lock","src/main.rs"]{
   let p=root.join(name);
   fs::OpenOptions::new().write(true).open(&p).map_err(|e|e.to_string())?.set_modified(stamp).map_err(|e|e.to_string())?;
   require(fs::metadata(&p).map_err(|e|e.to_string())?.modified().map_err(|e|e.to_string())?==stamp,"mtime not preserved")?;
  }
 }
 let content_keys=roots.iter().map(|root|->R<String>{
  let fields=["Cargo.toml","Cargo.lock","src/main.rs"].iter().map(|p|sha(&root.join(p))).collect::<R<Vec<_>>>()?;
  Ok(format!("{:x}",Sha256::digest(serde_json::to_vec(&fields).map_err(|e|e.to_string())?)))
 }).collect::<R<Vec<_>>>()?;
 require(content_keys[0]!=content_keys[1],"fixture source keys must differ")?;
 let run=|root:&Path,stage:&str|->R<Value>{
  let start=Instant::now();
  let o=Command::new("cargo").args(["build","--offline","--locked","--release","--message-format=json","--target-dir"]).arg(&target).current_dir(root).env("CARGO_INCREMENTAL","0").output().map_err(|e|e.to_string())?;
  require(o.status.success(),format!("{stage} build failed"))?;
  let elapsed=start.elapsed().as_millis();
  let mut exe=None;let mut fresh=None;
  for line in String::from_utf8(o.stdout).map_err(|e|e.to_string())?.lines(){
   let v:Value=serde_json::from_str(line).map_err(|e|e.to_string())?;
   if v["reason"]=="compiler-artifact"&&v["target"]["name"]=="lab-mtime-fixture"{if let Some(p)=v["executable"].as_str(){exe=Some(PathBuf::from(p));fresh=v["fresh"].as_bool();}}
  }
  let exe=exe.ok_or("mtime fixture executable missing")?;
  let r=Command::new(&exe).output().map_err(|e|e.to_string())?;
  require(r.status.success(),"mtime fixture executable failed")?;
  Ok(json!({"stage":stage,"fresh":fresh.ok_or("missing Cargo fresh bit")?,"actual_stdout":String::from_utf8_lossy(&r.stdout).trim(),"output_sha256":sha(&exe)?,"elapsed_ms":elapsed}))
 };
 let a=run(&roots[0],"source-a")?;require(a["actual_stdout"]=="source-A","wrong first source")?;
 let b=run(&roots[1],"compatible-prefix-reuse-untrusted")?;
 let reproduced=b["actual_stdout"]=="source-A";
 require(reproduced||b["actual_stdout"]=="source-B","unexpected reuse output")?;
 // Changed content keys invalidate local workspace artifacts on a compatible
 // restored cache. Keep independently pinned registry/source download caches.
 let clean=Command::new("cargo").args(["clean","--release","-p","lab-mtime-fixture","--target-dir"]).arg(&target).current_dir(&roots[1]).output().map_err(|e|e.to_string())?;
 require(clean.status.success(),format!("local package invalidation failed: {}",String::from_utf8_lossy(&clean.stderr)))?;
 let c=run(&roots[1],"local-package-clean-rebuild")?;
 require(c["actual_stdout"]=="source-B"&&c["fresh"]==false,"stale output survived local package invalidation")?;
 fs::remove_dir_all(&target).map_err(|e|e.to_string())?;
 Ok(json!({"classification":"negative-cache-boundary-fixture","same_source_mtime_epoch":1735689600,"content_keys":content_keys,"untrusted_reuse_stale_output_reproduced":reproduced,"stages":[a,b,c],"guard":"Exact same-source content identity required; compatible-prefix fallback invalidates local workspace artifacts before verified build."}))
}

pub fn bench(out:&Path)->R<Value>{
 require(!out.exists(),"benchmark output already exists")?;
 fs::create_dir_all(out).map_err(|e|e.to_string())?;
 let out=out.canonicalize().map_err(|e|e.to_string())?;
 let root=out.join("fixture");fixture(&root)?;
 let target=out.join("cache");
 let mut stages=Vec::new();
 stages.push(build(&root,&target,"cold","","0",14,&[],&out)?);
 stages.push(build(&root,&target,"no-op","","0",14,&["lab-consumer","lab-leaf","lab-sibling"],&out)?);
 write(&root,"leaf/src/lib.rs","include!(concat!(env!(\"OUT_DIR\"),\"/generated.rs\"));\npub fn value()->u32{2+GENERATED}\n")?;
 stages.push(build(&root,&target,"leaf-source","","0",15,&["lab-sibling"],&out)?);
 write(&root,"leaf/generated.txt","4\n")?;
 stages.push(build(&root,&target,"generated-input","","0",16,&["lab-sibling"],&out)?);
 stages.push(build(&root,&target,"build-env","","1",17,&["lab-sibling"],&out)?);
 stages.push(build(&root,&target,"compiler-flag","-C opt-level=1","1",17,&[],&out)?);
 stages.push(build(&root,&target,"flag-no-op","-C opt-level=1","1",17,&["lab-consumer","lab-leaf","lab-sibling"],&out)?);
 stages.push(build(&root,&out.join("clean-cache"),"clean-repeat","-C opt-level=1","1",17,&[],&out)?);
 let reproducible=stages[6]["linked_executable_sha256"]==stages[7]["linked_executable_sha256"];
 let boundary=same_mtime_probe(&out)?;
 let r=json!({"schema":1,"cache_boundary":boundary,"kind":"compile-link-invalidation-fixture","scope":"synthetic_build_graph_not_product_benchmark","status":"verified","reproducible_binary_hash":reproducible,"reproducibility_status":if reproducible{"verified"}else{"failed"},"toolchain":String::from_utf8_lossy(&Command::new("rustc").arg("-Vv").output().map_err(|e|e.to_string())?.stdout).trim(),"os":env::consts::OS,"arch":env::consts::ARCH,"stages":stages,"note":"Cargo JSON compiler-artifact fresh is unit-level reuse, actual executable ran each stage. Timing is whole cargo build wall clock, not isolated compiler/linker duration. No product speedup claim."});
 fs::write(out.join("build-receipt.json"),serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 // Remove transient benchmark caches; keep small evidence logs and source.
 fs::remove_dir_all(&target).map_err(|e|e.to_string())?;
 fs::remove_dir_all(out.join("clean-cache")).map_err(|e|e.to_string())?;
 Ok(r)
}
