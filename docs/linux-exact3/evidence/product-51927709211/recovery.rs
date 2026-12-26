use std::{fs,path::Path,process::Command};
// Source staging is leased by Exact. Build output lives in a dedicated,
// initially absent subdirectory so Cargo itself owns and tags the cache.
// Never manufacture a tag or clean an unrecognized existing directory.
fn recover_provider_receipt(
    target: &Path,
    dep_info: &Path,
    release: bool,
    manifest_path: &Path,
    command: impl FnOnce() -> Result<Command, String>,
) -> Result<(), String> {
    match fs::symlink_metadata(target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(_) => return Err("Linux provider cache is not a real directory".into()),
        Err(e) => return Err(e.to_string()),
    }
    let tag = target.join("CACHEDIR.TAG");
    let regular = fs::symlink_metadata(&tag).is_ok_and(|m| m.file_type().is_file());
    let valid = regular && fs::read(&tag).is_ok_and(|b| {
        b.starts_with(b"Signature: 8a477f597d28d172789f06886806bc55\n")
    });
    if !valid {
        return Err("Linux provider cache missing or invalid CACHEDIR.TAG; refusing existing output".into());
    }
    let profile = target.join(if release { "release" } else { "debug" });
    match fs::symlink_metadata(&profile) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Ok(metadata) if metadata.file_type().is_dir() => {}
        Ok(_) => return Err("Linux provider cache profile is not a real directory".into()),
        Err(e) => return Err(e.to_string()),
    }
    if dep_info.is_file() {
        return Ok(());
    }
    let cleaned = command()?
        .args(["clean", "--manifest-path"])
        .arg(manifest_path)
        .args(["--frozen", "-p", "exact-linux-provider", "--target-dir"])
        .arg(target)
        .output()
        .map_err(|e| e.to_string())?;
    if !cleaned.status.success() {
        return Err(format!(
            "Linux provider receipt recovery failed: {}",
            String::from_utf8_lossy(&cleaned.stderr)
        ));
    }
    Ok(())
}

#[test]
fn real_cold_recovery_and_invalid_cache() {
 let temp=std::env::temp_dir().join(format!("linux-provider-recovery-{}",std::process::id()));
 fs::create_dir(&temp).unwrap();
 let app=temp.join("app");let target=temp.join("target");
 fs::create_dir(&app).unwrap();fs::create_dir(app.join("src")).unwrap();
 fs::write(app.join("Cargo.toml"),"[workspace]\n[package]\nname=\"exact-linux-provider\"\nversion=\"0.1.0\"\nedition=\"2021\"\n").unwrap();
 fs::write(app.join("Cargo.lock"),"version=4\n[[package]]\nname=\"exact-linux-provider\"\nversion=\"0.1.0\"\n").unwrap();
 fs::write(app.join("src/main.rs"),"fn main(){println!(\"real\");}").unwrap();
 let dep=app.join("inputs-debug.d");let manifest=app.join("Cargo.toml");
 let cmd=|| {let mut c=Command::new(std::env::var("REAL_CARGO").unwrap());c.current_dir(&app).env("RUSTC",std::env::var("REAL_RUSTC").unwrap());Ok(c)};
 recover_provider_receipt(&target,&dep,false,&manifest,&cmd).unwrap();
 assert!(!target.join("CACHEDIR.TAG").exists());
 let build=|| {let o=cmd().unwrap().args(["build","--frozen","--target-dir"]).arg(&target).arg("--message-format=json").output().unwrap();assert!(o.status.success(),"{}",String::from_utf8_lossy(&o.stderr));String::from_utf8(o.stdout).unwrap()};
 assert!(build().contains("\"fresh\":false"));
 assert!(target.join("CACHEDIR.TAG").is_file());
 fs::write(&dep,b"receipt").unwrap();
 recover_provider_receipt(&target,&dep,false,&manifest,&cmd).unwrap();
 assert!(build().contains("\"fresh\":true"));
 fs::write(app.join("src/main.rs"),"fn main(){println!(\"changed\");}").unwrap();
 assert!(build().contains("\"fresh\":false"));
 assert!(build().contains("\"fresh\":true"));
 fs::remove_file(&dep).unwrap();
 recover_provider_receipt(&target,&dep,false,&manifest,&cmd).unwrap();
 assert!(build().contains("\"fresh\":false"));
 fs::write(target.join("CACHEDIR.TAG"),b"invalid").unwrap();
 let sentinel=target.join("debug/unrelated");fs::write(&sentinel,b"must survive").unwrap();
 let err=recover_provider_receipt(&target,&dep,false,&manifest,&cmd).unwrap_err();
 assert!(err.contains("CACHEDIR.TAG"),"{err}");
 assert_eq!(fs::read(sentinel).unwrap(),b"must survive");
 let alias=temp.join("alias"); std::os::unix::fs::symlink(&target,&alias).unwrap();
 assert!(recover_provider_receipt(&alias,&dep,false,&manifest,&cmd).unwrap_err().contains("not a real directory"));
 fs::remove_dir_all(temp).unwrap();
}

