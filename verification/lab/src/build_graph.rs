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
 let r=json!({"schema":1,"kind":"compile-link-invalidation-fixture","scope":"synthetic_build_graph_not_product_benchmark","status":"verified","reproducible_binary_hash":reproducible,"reproducibility_status":if reproducible{"verified"}else{"failed"},"toolchain":String::from_utf8_lossy(&Command::new("rustc").arg("-Vv").output().map_err(|e|e.to_string())?.stdout).trim(),"os":env::consts::OS,"arch":env::consts::ARCH,"stages":stages,"note":"Cargo JSON compiler-artifact fresh is unit-level reuse, actual executable ran each stage. Timing is whole cargo build wall clock, not isolated compiler/linker duration. No product speedup claim."});
 fs::write(out.join("build-receipt.json"),serde_json::to_vec_pretty(&r).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
 // Remove transient benchmark caches; keep small evidence logs and source.
 fs::remove_dir_all(&target).map_err(|e|e.to_string())?;
 fs::remove_dir_all(out.join("clean-cache")).map_err(|e|e.to_string())?;
 Ok(r)
}
