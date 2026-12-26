//! Exact 3 catalog durability boundary, not a second machine domain.
//! app.ts validates and calculates the next catalog; the host store admits
//! one complete catalog + ten override arrays by expected revision.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const FORMAT: u32 = 1;
pub const MAX_REVISION: u64 = 9_007_199_254_740_991; // exact JS integer
pub const MAX_BYTES: usize = 1024 * 1024;
pub const OVERRIDES: [&str; 10] = [
    "decorationOverrides", "launchOverrides", "socketOverrides",
    "hostOverrides", "portOverrides", "userOverrides", "profileTouch",
    "profileEmulation", "profileGraphics", "profileScale",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Payload {
    pub catalog_json: String,
    pub overrides: BTreeMap<String, Vec<String>>,
}

impl Payload {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.catalog_json.len() > MAX_BYTES {
            return Err("catalog byte limit");
        }
        let catalog: serde_json::Value =
            serde_json::from_str(&self.catalog_json).map_err(|_| "invalid catalog JSON")?;
        if !catalog.is_object()
            || !["profiles", "tags", "links"].iter().all(|key| catalog[*key].is_array())
            || !catalog["nextTag"].as_u64().is_some_and(|n| n <= MAX_REVISION)
        {
            return Err("invalid catalog envelope");
        }
        if self.overrides.len() != OVERRIDES.len()
            || !OVERRIDES.iter().all(|key| self.overrides.get(*key).is_some_and(|entries| {
                entries.len() <= 32 && entries.iter().all(|v| v.len() <= 8192)
            }))
        {
            return Err("invalid complete profile override set");
        }
        if serde_json::to_vec(self).map_err(|_| "invalid payload")?.len() > MAX_BYTES {
            return Err("profile payload byte limit");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snapshot {
    pub format: u32,
    pub revision: u64,
    pub payload: Payload,
}

impl Snapshot {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.format != FORMAT || !(1..=MAX_REVISION).contains(&self.revision) {
            return Err("invalid profile snapshot revision or format");
        }
        self.payload.validate()
    }
}

/// Distinguish refusal before atomic install from a failed durability check
/// after install; only the former promises the old snapshot remains intact.
#[derive(Debug)]
pub enum StoreError {
    Invalid(&'static str),
    Corrupt,
    Conflict { actual: u64 },
    NotCommitted(std::io::Error),
    Indeterminate { revision: u64, source: std::io::Error },
}

#[cfg(unix)]
pub mod native {
    use super::*;
    use rustix::fs::{Mode, OFlags};
    use std::{
        fs::{self, File},
        io::{self, Read, Write},
        os::unix::fs::{DirBuilderExt, MetadataExt},
        path::{Path, PathBuf},
    };

    const SNAPSHOT: &str = "exact-profile-catalog-v1.json";
    const LOCK: &str = "exact-profile-catalog.lock";

    #[derive(Debug, Clone)]
    pub struct FileStore {
        dir: PathBuf,
    }

    #[derive(Clone, Copy)]
    enum Phase { BeforeInstall, AfterInstall }

    fn private_file(file: &File) -> io::Result<()> {
        let meta = file.metadata()?;
        if !meta.is_file() || meta.uid() != rustix::process::geteuid().as_raw()
            || meta.mode() & 0o077 != 0
        {
            return Err(io::Error::other("profile store file is not private and regular"));
        }
        Ok(())
    }

    impl FileStore {
        /// Host supplies its dedicated app-private directory, not a pathname
        /// from catalog data or a user's remote machine.
        pub fn open(dir: &Path) -> Result<Self, StoreError> {
            if !dir.is_absolute() {
                return Err(StoreError::Invalid("app-private profile store path must be absolute"));
            }
            let result = (|| -> io::Result<()> {
                match fs::symlink_metadata(dir) {
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {
                        fs::DirBuilder::new().mode(0o700).create(dir)?;
                    }
                    Err(e) => return Err(e),
                }
                let meta = fs::symlink_metadata(dir)?;
                if !meta.is_dir() || meta.uid() != rustix::process::geteuid().as_raw()
                    || meta.mode() & 0o077 != 0
                {
                    return Err(io::Error::other("profile store directory is not private"));
                }
                Ok(())
            })();
            result.map_err(StoreError::NotCommitted)?;
            Ok(Self { dir: dir.to_path_buf() })
        }

        fn lock(&self) -> Result<File, StoreError> {
            let path = self.dir.join(LOCK);
            let fd = rustix::fs::open(
                path,
                OFlags::RDWR | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::RUSR | Mode::WUSR,
            ).map_err(|e| StoreError::NotCommitted(e.into()))?;
            let file = File::from(fd);
            private_file(&file).map_err(StoreError::NotCommitted)?;
            file.lock().map_err(StoreError::NotCommitted)?;
            Ok(file)
        }

        fn read_locked(&self) -> Result<Option<Snapshot>, StoreError> {
            let file = match rustix::fs::open(
                self.dir.join(SNAPSHOT),
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            ) {
                Ok(fd) => File::from(fd),
                Err(rustix::io::Errno::NOENT) => return Ok(None),
                Err(e) => return Err(StoreError::NotCommitted(e.into())),
            };
            private_file(&file).map_err(StoreError::NotCommitted)?;
            let mut bytes = Vec::new();
            file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes).map_err(StoreError::NotCommitted)?;
            if bytes.len() > MAX_BYTES { return Err(StoreError::Corrupt) }
            let snapshot: Snapshot = serde_json::from_slice(&bytes).map_err(|_| StoreError::Corrupt)?;
            snapshot.validate().map_err(|_| StoreError::Corrupt)?;
            Ok(Some(snapshot))
        }

        pub fn load(&self) -> Result<Option<Snapshot>, StoreError> {
            let _lock = self.lock()?;
            self.read_locked()
        }

        pub fn commit(&self, expected: u64, payload: Payload) -> Result<Snapshot, StoreError> {
            self.commit_with(expected, payload, |_| Ok(()))
        }

        fn commit_with(
            &self,
            expected: u64,
            payload: Payload,
            mut checkpoint: impl FnMut(Phase) -> io::Result<()>,
        ) -> Result<Snapshot, StoreError> {
            payload.validate().map_err(StoreError::Invalid)?;
            let _lock = self.lock()?;
            let actual = self.read_locked()?.map_or(0, |s| s.revision);
            if actual != expected { return Err(StoreError::Conflict { actual }) }
            let revision = actual.checked_add(1)
                .filter(|next| *next <= MAX_REVISION)
                .ok_or(StoreError::Invalid("profile revision exhausted"))?;
            let snapshot = Snapshot { format: FORMAT, revision, payload };
            let bytes = serde_json::to_vec(&snapshot).map_err(|_| StoreError::Invalid("snapshot encoding"))?;
            if bytes.len() > MAX_BYTES { return Err(StoreError::Invalid("snapshot byte limit")) }
            let mut pending = tempfile::NamedTempFile::new_in(&self.dir).map_err(StoreError::NotCommitted)?;
            pending.write_all(&bytes).map_err(StoreError::NotCommitted)?;
            pending.as_file().sync_all().map_err(StoreError::NotCommitted)?;
            checkpoint(Phase::BeforeInstall).map_err(StoreError::NotCommitted)?;
            pending.persist(self.dir.join(SNAPSHOT)).map_err(|e| StoreError::NotCommitted(e.error))?;
            // Atomic replacement was visible. A failure here cannot be called
            // rollback; the host must reconcile by reading the stored revision.
            checkpoint(Phase::AfterInstall)
                .and_then(|()| File::open(&self.dir)?.sync_all())
                .map_err(|source| StoreError::Indeterminate { revision, source })?;
            Ok(snapshot)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        fn test_directory() -> tempfile::TempDir {
            let dir = tempfile::tempdir().unwrap();
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
            dir
        }

        fn payload(name: &str) -> Payload {
            Payload {
                catalog_json: serde_json::json!({
                    "profiles": [{"id":"test","name":name}],
                    "tags": [], "links": [], "nextTag": 0
                }).to_string(),
                overrides: OVERRIDES.into_iter().map(|key| (key.into(), vec![name.into()])).collect(),
            }
        }

        #[test]
        fn exact_catalog_creates_private_directory_and_refuses_nonprivate_existing_directory() {
            let parent = tempfile::tempdir().unwrap();
            let private = parent.path().join("private");
            let store = FileStore::open(&private).unwrap();
            assert_eq!(fs::metadata(&private).unwrap().mode() & 0o777, 0o700);
            assert!(store.load().unwrap().is_none());
            let public = parent.path().join("public");
            fs::DirBuilder::new().mode(0o755).create(&public).unwrap();
            fs::set_permissions(&public, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(FileStore::open(&public).is_err());
        }

        #[test]
        fn exact_catalog_save_refusal_preserves_all_ten_overrides_and_reload() {
            let dir = test_directory();
            let store = FileStore::open(dir.path()).unwrap();
            assert!(store.load().unwrap().is_none());
            let old = store.commit(0, payload("old")).unwrap();
            let bytes = fs::read(dir.path().join(SNAPSHOT)).unwrap();
            let refused = store.commit_with(1, payload("new"), |phase| match phase {
                Phase::BeforeInstall => Err(io::Error::other("injected pre-install failure")),
                _ => Ok(()),
            });
            assert!(matches!(refused, Err(StoreError::NotCommitted(_))));
            assert_eq!(fs::read(dir.path().join(SNAPSHOT)).unwrap(), bytes);
            let reopened = FileStore::open(dir.path()).unwrap();
            assert_eq!(reopened.load().unwrap(), Some(old));
            let new = reopened.commit(1, payload("new")).unwrap();
            assert_eq!(new.revision, 2);
            assert_eq!(new.payload.overrides.len(), 10);
            assert_eq!(FileStore::open(dir.path()).unwrap().load().unwrap(), Some(new));
            assert!(matches!(reopened.commit(1, payload("stale")), Err(StoreError::Conflict { actual: 2 })));
        }

        #[test]
        fn exact_catalog_postinstall_failure_is_indeterminate_not_rollback() {
            let dir = test_directory();
            let store = FileStore::open(dir.path()).unwrap();
            store.commit(0, payload("old")).unwrap();
            let result = store.commit_with(1, payload("new"), |phase| match phase {
                Phase::AfterInstall => Err(io::Error::other("injected post-install failure")),
                _ => Ok(()),
            });
            assert!(matches!(result, Err(StoreError::Indeterminate { revision: 2, .. })));
            let actual = FileStore::open(dir.path()).unwrap().load().unwrap().unwrap();
            assert_eq!(actual.revision, 2);
            assert_eq!(actual.payload, payload("new"));
        }

        #[test]
        fn exact_catalog_concurrent_writers_only_one_revision_wins() {
            let dir = test_directory();
            let store = FileStore::open(dir.path()).unwrap();
            store.commit(0, payload("initial")).unwrap();
            let first = store.clone();
            let second = store.clone();
            let a = std::thread::spawn(move || first.commit(1, payload("first")));
            let b = std::thread::spawn(move || second.commit(1, payload("second")));
            let (a, b) = (a.join().unwrap(), b.join().unwrap());
            assert_ne!(a.is_ok(), b.is_ok());
            assert!(matches!(a, Err(StoreError::Conflict { actual: 2 }))
                || matches!(b, Err(StoreError::Conflict { actual: 2 })));
            assert_eq!(store.load().unwrap().unwrap().revision, 2);
        }

        #[test]
        fn exact_catalog_rejects_incomplete_oversize_corrupt_and_symlink() {
            let dir = test_directory();
            let store = FileStore::open(dir.path()).unwrap();
            let mut incomplete = payload("invalid");
            incomplete.overrides.remove("profileTouch");
            assert!(matches!(store.commit(0, incomplete), Err(StoreError::Invalid(_))));
            let mut oversized = payload("invalid");
            oversized.overrides.insert("profileTouch".into(), vec!["x".into(); 33]);
            assert!(matches!(store.commit(0, oversized), Err(StoreError::Invalid(_))));
            assert!(store.load().unwrap().is_none());
            store.commit(0, payload("old")).unwrap();
            let path = dir.path().join(SNAPSHOT);
            fs::write(&path, b"corrupt").unwrap();
            assert!(matches!(store.load(), Err(StoreError::Corrupt)));
            assert!(matches!(store.commit(1, payload("new")), Err(StoreError::Corrupt)));
            assert_eq!(fs::read(&path).unwrap(), b"corrupt");
            fs::remove_file(&path).unwrap();
            let outside = dir.path().join("outside");
            fs::write(&outside, b"unchanged").unwrap();
            std::os::unix::fs::symlink(&outside, &path).unwrap();
            assert!(store.commit(0, payload("new")).is_err());
            assert_eq!(fs::read(outside).unwrap(), b"unchanged");
        }
    }
}
