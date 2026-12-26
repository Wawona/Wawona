//! Actual registry archive tests for the isolated source bootstrap.
//! Run explicitly with WWN_SMITHAY_ARCHIVE and --ignored.
#[path = "../src/source_patches.rs"]
mod source_patches;

use source_patches::{materialize, SourcePatchArgs};
use std::{fs, path::{Path, PathBuf}, time::Instant};

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
fn args(archive: Option<PathBuf>, dest: &Path, check: bool) -> SourcePatchArgs {
    SourcePatchArgs { dependency: "smithay".into(), archive, fetch: false, destination: Some(dest.to_owned()), check }
}

#[test]
#[ignore = "requires exact pinned upstream Smithay registry archive; hosted source bootstrap gate"]
fn actual_registry_archive_reproducible_and_tamper_refused() -> anyhow::Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let archive = PathBuf::from(std::env::var_os("WWN_SMITHAY_ARCHIVE").expect("pinned archive"));
    let archive = archive.canonicalize()?;
    let root = Temp(std::env::temp_dir().join(format!("wwn-smithay-source-{}-{}",std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos())));
    fs::create_dir(&root.0)?;
    fs::create_dir(root.0.join("third_party"))?;
    let patch = fs::read(repo.join("third_party/smithay-touch-cancel.patch"))?;
    let lock = fs::read(repo.join("Cargo.lock"))?;
    fs::write(root.0.join("third_party/smithay-touch-cancel.patch"), &patch)?;
    fs::write(root.0.join("Cargo.lock"), &lock)?;

    let a = root.0.join("a");
    let b = root.0.join("b");
    let cache = root.0.join(".deps/cache/source");
    fs::create_dir_all(&cache)?;
    let cache = cache.join("smithay-0.7.0-740cea6927892bc182d5bf70c8f79806c8bc9f68f2fb96e55a30be171b63af98.crate");
    fs::copy(&archive,&cache)?;

    // Two fresh paths independently extract and patch, second uses local
    // cache without an archive argument or network permission.
    let start=Instant::now();
    let first=materialize(&root.0,&args(Some(archive.clone()),&a,false))?;
    let first_ms=start.elapsed().as_secs_f64()*1000.0;
    let start=Instant::now();
    let second=materialize(&root.0,&args(None,&b,false))?;
    let second_ms=start.elapsed().as_secs_f64()*1000.0;
    let src=a.join("src/input/touch/mod.rs");
    let before=fs::metadata(&src)?.modified()?;
    let start=Instant::now();
    let reused=materialize(&root.0,&args(None,&a,true))?;
    let reuse_ms=start.elapsed().as_secs_f64()*1000.0;
    for key in ["source_key","tree_sha256","files","file_count","cargo_root_lock_sha256"] {
        assert_eq!(first[key],second[key]);
        assert_eq!(first[key],reused[key]);
    }
    assert_eq!(fs::metadata(&src)?.modified()?,before);
    assert_eq!(first["cache_hit"],false);
    assert_eq!(second["cache_hit"],false);
    assert_eq!(reused["cache_hit"],true);
    assert_eq!(first["patched_touch_sha256"],"c11deb982f3794775c03170e04650d04a500d3ddba78db2d588f88e61cd7f1b5");

    // Same-mtime source corruption must fail. No repair/overwrite occurs.
    let correct=fs::read(&src)?;
    fs::write(&src,b"wrong source")?;
    fs::File::options().write(true).open(&src)?.set_times(fs::FileTimes::new().set_modified(before))?;
    assert_eq!(fs::metadata(&src)?.modified()?,before);
    assert!(materialize(&root.0,&args(None,&a,true)).is_err());
    assert_eq!(fs::read(&src)?,b"wrong source");
    fs::write(&src,&correct)?;
    fs::write(a.join("unexpected.rs"),b"unexpected")?;
    assert!(materialize(&root.0,&args(None,&a,false)).is_err());
    fs::remove_file(a.join("unexpected.rs"))?;
    fs::remove_file(a.join("LICENSE.txt"))?;
    assert!(materialize(&root.0,&args(None,&a,true)).is_err());

    let absent=root.0.join("absent");
    assert!(materialize(&root.0,&args(None,&absent,true)).is_err());
    assert!(!absent.exists());
    let bad=root.0.join("bad.crate");
    fs::write(&bad,b"bad archive")?;
    assert!(materialize(&root.0,&args(Some(bad),&absent,false)).is_err());
    assert!(!absent.exists());
    fs::write(&cache,b"tampered cache")?;
    assert!(materialize(&root.0,&args(None,&absent,false)).is_err());
    assert!(!absent.exists());
    fs::copy(&archive,&cache)?;
    #[cfg(unix)]
    {
        let t=b.join("src/input/touch/mod.rs");
        fs::remove_file(&t)?;
        std::os::unix::fs::symlink(&src,&t)?;
        assert!(materialize(&root.0,&args(None,&b,true)).is_err());
    }
    fs::write(root.0.join("third_party/smithay-touch-cancel.patch"),b"bad patch")?;
    assert!(materialize(&root.0,&args(None,&absent,false)).is_err());
    assert!(!absent.exists());
    fs::write(root.0.join("third_party/smithay-touch-cancel.patch"),&patch)?;
    let changed=String::from_utf8(lock.clone())?.replace("740cea6927892bc182d5bf70c8f79806c8bc9f68f2fb96e55a30be171b63af98","0000000000000000000000000000000000000000000000000000000000000000");
    fs::write(root.0.join("Cargo.lock"),changed.as_bytes())?;
    assert!(materialize(&root.0,&args(None,&absent,false)).is_err());
    assert!(!absent.exists());
    assert_eq!(fs::read(root.0.join("Cargo.lock"))?,changed.as_bytes());
    fs::write(root.0.join("Cargo.lock"),&lock)?;
    assert_eq!(fs::read(repo.join("Cargo.lock"))?,lock);

    println!("SOURCE_BOOTSTRAP_RECEIPT={}",serde_json::json!({
        "source_key": first["source_key"],"tree_sha256":first["tree_sha256"],"file_count":first["file_count"],
        "archive_sha256":first["archive_sha256"],"patch_sha256":first["patch_sha256"],
        "bootstrap_source_sha256":first["bootstrap_source_sha256"],"root_lock_sha256":first["cargo_root_lock_sha256"],
        "fresh_two_paths":true,"offline_cache":true,"same_mtime_tamper_refused":true,
        "extra_missing_file_refused":true,"bad_archive_patch_lock_refused":true,"symlink_refused":cfg!(unix),
        "root_lock_unchanged":true,"first_ms":first_ms,"second_ms":second_ms,"no_op_ms":reuse_ms
    }));
    Ok(())
}
