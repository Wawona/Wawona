//! Publish Wayland client identity for the machine-session CLI.
//!
//! The host records the OS peer pid from the accepted socket and the HWND of
//! each mapped toplevel owned by that client. The CLI matches a launched
//! application to that snapshot. Window titles are not identity.
//!
//! Publication is event-driven. The render loop submits a snapshot only when
//! client or toplevel identity changes. A worker writes the latest coherent
//! generation off the render thread. Close requests use a dedicated directory
//! so snapshot writes do not wake the render thread.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    MoveFileExW, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const MAX_PUBLISH_ATTEMPTS: u32 = 6;
const CLOSE_FALLBACK_MS: u64 = 100;
const STOP_JOIN_MS: u64 = 2000;

#[derive(Clone, Copy)]
pub struct ClientIdentity {
    pub peer_pid: u32,
    pub peer_created: u64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct Snapshot {
    generation: u64,
    host_pid: u32,
    host_created: u64,
    clients: Vec<ClientRow>,
    windows: Vec<WindowRow>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ClientRow {
    id: u32,
    peer_pid: u32,
    peer_created: u64,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct WindowRow {
    window_id: u64,
    client_id: u64,
    hwnd: isize,
    mapped: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
struct PublishStatus {
    host_pid: u32,
    host_created: u64,
    submitted: u64,
    published: u64,
    error: Option<String>,
}

struct Pending {
    generation: u64,
    body: Vec<u8>,
}

struct Publisher {
    dir: PathBuf,
    pending: Mutex<Option<Pending>>,
    wake: Condvar,
    stop: AtomicBool,
    writes: AtomicU64,
    submitted: Mutex<Option<Vec<u8>>>,
    generation: AtomicU64,
    published: AtomicU64,
    error: Mutex<Option<String>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    finished: AtomicBool,
}

static HOST: OnceLock<(u32, u64)> = OnceLock::new();
static PUBLISHER: OnceLock<Arc<Publisher>> = OnceLock::new();
static SESSION: OnceLock<PathBuf> = OnceLock::new();

#[cfg(test)]
static FORCE_WATCH_FAIL: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
static FORCE_REARM_FAIL: AtomicBool = AtomicBool::new(false);

pub fn session_dir() -> Option<PathBuf> {
    if let Some(dir) = SESSION.get() {
        return Some(dir.clone());
    }
    std::env::var_os("WWN_MACHINE_LOCK")?;
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let _ = SESSION.set(dir.clone());
    Some(dir)
}

pub fn peer_created(pid: u32) -> u64 {
    if pid == 0 {
        return 0;
    }
    // SAFETY: the handle is closed before return.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let times = GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user);
        let _ = CloseHandle(handle);
        if times.is_err() {
            return 0;
        }
        ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64
    }
}

fn host_identity() -> (u32, u64) {
    *HOST.get_or_init(|| {
        let pid = unsafe { GetCurrentProcessId() };
        (pid, peer_created(pid))
    })
}

pub fn host_created() -> u64 {
    host_identity().1
}

fn session_nonce() -> String {
    std::env::var("WWN_MACHINE_NONCE").unwrap_or_default()
}

pub fn start(dir: &Path) {
    let publisher = publisher(dir);
    let _ = publisher;
}

fn publisher(dir: &Path) -> Arc<Publisher> {
    PUBLISHER
        .get_or_init(|| Publisher::open(dir.to_path_buf()))
        .clone()
}

impl Publisher {
    fn open(dir: PathBuf) -> Arc<Self> {
        let shared = Arc::new(Publisher {
            dir,
            pending: Mutex::new(None),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
            writes: AtomicU64::new(0),
            submitted: Mutex::new(None),
            generation: AtomicU64::new(0),
            published: AtomicU64::new(0),
            error: Mutex::new(None),
            thread: Mutex::new(None),
            finished: AtomicBool::new(false),
        });
        let worker = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("wawona-identity".into())
            .spawn(move || worker.run())
            .expect("identity publisher thread");
        *shared.thread.lock().expect("identity thread slot") = Some(handle);
        shared
    }

    fn run(&self) {
        loop {
            let pending = {
                let mut slot = self.pending.lock().expect("identity pending");
                while slot.is_none() && !self.stop.load(Ordering::SeqCst) {
                    slot = self.wake.wait(slot).expect("identity wait");
                }
                if self.stop.load(Ordering::SeqCst) && slot.is_none() {
                    self.finished.store(true, Ordering::SeqCst);
                    return;
                }
                slot.take()
            };
            let Some(mut pending) = pending else {
                continue;
            };
            let _ = write_status(&self.dir, self.status_now());
            let mut attempt = 0u32;
            loop {
                if let Some(newer) = self.pending.lock().expect("identity pending").take() {
                    pending = newer;
                    attempt = 0;
                }
                match write_snapshot(&self.dir, pending.generation, &pending.body) {
                    Ok(()) => {
                        self.writes.fetch_add(1, Ordering::SeqCst);
                        self.published.store(pending.generation, Ordering::SeqCst);
                        *self.error.lock().expect("identity error") = None;
                        let _ = write_status(&self.dir, self.status_now());
                        break;
                    }
                    Err(err) => {
                        attempt += 1;
                        eprintln!("[wawona-windows-host] identity publish failed: {err}");
                        *self.error.lock().expect("identity error") = Some(err);
                        let _ = write_status(&self.dir, self.status_now());
                        if self.stop.load(Ordering::SeqCst) || attempt >= MAX_PUBLISH_ATTEMPTS {
                            if let Some(newer) =
                                self.pending.lock().expect("identity pending").take()
                            {
                                pending = newer;
                                attempt = 0;
                                continue;
                            }
                            break;
                        }
                        let shift = attempt.saturating_sub(1).min(5);
                        thread::sleep(Duration::from_millis(20u64 << shift));
                    }
                }
            }
            if self.stop.load(Ordering::SeqCst)
                && self.pending.lock().expect("identity pending").is_none()
            {
                self.finished.store(true, Ordering::SeqCst);
                return;
            }
        }
    }

    fn status_now(&self) -> PublishStatus {
        let (host_pid, host_created) = host_identity();
        PublishStatus {
            host_pid,
            host_created,
            submitted: self.generation.load(Ordering::SeqCst),
            published: self.published.load(Ordering::SeqCst),
            error: self.error.lock().expect("identity error").clone(),
        }
    }

    fn submit(&self, mut snapshot: Snapshot) {
        let comparable = snapshot_bytes(&snapshot);
        let mut submitted = self.submitted.lock().expect("identity submitted");
        if submitted.as_ref() == Some(&comparable) {
            return;
        }
        *submitted = Some(comparable);
        drop(submitted);
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        snapshot.generation = generation;
        let body = serde_json::to_vec(&snapshot).expect("identity snapshot");
        let mut slot = self.pending.lock().expect("identity pending");
        *slot = Some(Pending { generation, body });
        drop(slot);
        self.wake.notify_one();
    }

    fn stop_and_join(&self) {
        {
            let _slot = self.pending.lock().expect("identity pending");
            self.stop.store(true, Ordering::SeqCst);
        }
        self.wake.notify_all();
        if let Some(handle) = self.thread.lock().expect("identity thread slot").take() {
            let deadline = Instant::now() + Duration::from_millis(STOP_JOIN_MS);
            while !self.finished.load(Ordering::SeqCst) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            if self.finished.load(Ordering::SeqCst) {
                let _ = handle.join();
            } else {
                eprintln!("[wawona-windows-host] identity publisher did not stop in time");
            }
        }
    }
}

fn snapshot_bytes(snapshot: &Snapshot) -> Vec<u8> {
    let mut copy = snapshot.clone();
    copy.generation = 0;
    serde_json::to_vec(&copy).unwrap_or_default()
}

pub fn publish(
    dir: &Path,
    clients: &HashMap<u32, ClientIdentity>,
    owners: &HashMap<u64, u64>,
    windows: &HashMap<u64, HWND>,
) {
    let snapshot = build_snapshot(clients, owners, windows);
    publisher(dir).submit(snapshot);
}

pub fn write_count() -> u64 {
    PUBLISHER
        .get()
        .map(|publisher| publisher.writes.load(Ordering::SeqCst))
        .unwrap_or(0)
}

pub fn stop() {
    let Some(publisher) = PUBLISHER.get() else {
        return;
    };
    publisher.stop_and_join();
}

fn build_snapshot(
    clients: &HashMap<u32, ClientIdentity>,
    owners: &HashMap<u64, u64>,
    windows: &HashMap<u64, HWND>,
) -> Snapshot {
    let (host_pid, host_created) = host_identity();
    let mut client_rows: Vec<ClientRow> = clients
        .iter()
        .map(|(id, client)| ClientRow {
            id: *id,
            peer_pid: client.peer_pid,
            peer_created: client.peer_created,
        })
        .collect();
    client_rows.sort_by_key(|row| row.id);
    let mut window_rows = Vec::new();
    for (window_id, client_id) in owners {
        let Some(hwnd) = windows.get(window_id) else {
            continue;
        };
        if !hwnd_owned_by_host(*hwnd, host_pid) {
            continue;
        }
        // SAFETY: hwnd was created by this host process.
        let mapped = unsafe { IsWindowVisible(*hwnd).as_bool() };
        window_rows.push(WindowRow {
            window_id: *window_id,
            client_id: *client_id,
            hwnd: hwnd.0 as isize,
            mapped,
        });
    }
    window_rows.sort_by_key(|row| row.window_id);
    Snapshot {
        generation: 0,
        host_pid,
        host_created,
        clients: client_rows,
        windows: window_rows,
    }
}

fn hwnd_owned_by_host(hwnd: HWND, host_pid: u32) -> bool {
    let mut pid = 0u32;
    // SAFETY: hwnd comes from this host's window map.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid == host_pid
}

fn write_snapshot(dir: &Path, generation: u64, body: &[u8]) -> Result<(), String> {
    write_atomic(dir, "clients.json", &format!("clients.{generation}"), body)
}

fn write_status(dir: &Path, status: PublishStatus) -> Result<(), String> {
    let body = serde_json::to_vec(&status).map_err(|err| err.to_string())?;
    write_atomic(dir, "clients.status", "clients.status", &body)
}

fn write_atomic(dir: &Path, dest_name: &str, tmp_stem: &str, body: &[u8]) -> Result<(), String> {
    reject_reparse(dir)?;
    let dest = dir.join(dest_name);
    reject_reparse(&dest)?;
    let mut tmp = dir.join(format!("{tmp_stem}.{}.tmp", std::process::id()));
    let mut attempt = 0u32;
    let mut file = loop {
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && attempt < 8 => {
                attempt += 1;
                tmp = dir.join(format!("{tmp_stem}.{}.{attempt}.tmp", std::process::id()));
            }
            Err(err) => return Err(err.to_string()),
        }
    };
    if let Err(err) = file.write_all(body).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    drop(file);
    let tmp_wide = wide(&tmp);
    let dest_wide = wide(&dest);
    // SAFETY: both paths are NUL-terminated UTF-16 and the temp file is complete.
    let moved = unsafe {
        MoveFileExW(
            PCWSTR(tmp_wide.as_ptr()),
            PCWSTR(dest_wide.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if let Err(err) = moved {
        let _ = fs::remove_file(&tmp);
        return Err(err.to_string());
    }
    Ok(())
}

fn reject_reparse(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 => {
            Err(format!("reparse path is not allowed: {}", path.display()))
        }
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn close_dir(session: &Path) -> PathBuf {
    session.join("close")
}

#[derive(Debug, Deserialize)]
struct CloseRequest {
    host_pid: u32,
    host_created: u64,
    nonce: String,
    windows: Vec<u64>,
}

pub struct CloseInbox {
    rx: Receiver<u64>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

unsafe impl Send for CloseInbox {}

impl CloseInbox {
    pub fn start(dir: &Path) -> Self {
        let close = close_dir(dir);
        let _ = fs::create_dir_all(&close);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker_dir = dir.to_path_buf();
        let thread = thread::Builder::new()
            .name("wawona-close".into())
            .spawn(move || close_worker(worker_dir, tx, worker_stop))
            .ok();
        Self {
            rx,
            stop,
            thread: Mutex::new(thread),
        }
    }

    pub fn drain(&self) -> Vec<u64> {
        let mut windows = Vec::new();
        while let Ok(window_id) = self.rx.try_recv() {
            windows.push(window_id);
        }
        windows
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.lock().expect("close thread slot").take() {
            let deadline = Instant::now() + Duration::from_millis(STOP_JOIN_MS);
            while !handle.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
            if handle.is_finished() {
                let _ = handle.join();
            } else {
                eprintln!("[wawona-windows-host] close watcher did not stop in time");
            }
        }
    }
}

impl Drop for CloseInbox {
    fn drop(&mut self) {
        if !self.stop.load(Ordering::SeqCst) {
            self.stop();
        }
    }
}

fn close_worker(session: PathBuf, tx: Sender<u64>, stop: Arc<AtomicBool>) {
    let close = close_dir(&session);
    let mut watch = open_close_watch(&close);
    if watch.is_none() {
        eprintln!("[wawona-windows-host] close watch unavailable; using bounded fallback");
    }
    consume_close_requests(&session, &tx);
    while !stop.load(Ordering::SeqCst) {
        if let Some(handle) = watch {
            // SAFETY: handle comes from FindFirstChangeNotificationW.
            let waited = unsafe { WaitForSingleObject(handle, CLOSE_FALLBACK_MS as u32) };
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if waited == WAIT_OBJECT_0 {
                if !rearm_close_watch(handle) {
                    eprintln!(
                        "[wawona-windows-host] close watch rearm failed; using bounded fallback"
                    );
                    close_watch_handle(handle);
                    watch = None;
                }
                consume_close_requests(&session, &tx);
                continue;
            }
            if waited == WAIT_TIMEOUT {
                consume_close_requests(&session, &tx);
                continue;
            }
            eprintln!("[wawona-windows-host] close watch wait failed; using bounded fallback");
            close_watch_handle(handle);
            watch = None;
            continue;
        }
        thread::sleep(Duration::from_millis(CLOSE_FALLBACK_MS));
        consume_close_requests(&session, &tx);
    }
    if let Some(handle) = watch {
        close_watch_handle(handle);
    }
}

fn open_close_watch(dir: &Path) -> Option<HANDLE> {
    #[cfg(test)]
    if FORCE_WATCH_FAIL.load(Ordering::SeqCst) {
        return None;
    }
    if reject_reparse(dir).is_err() {
        return None;
    }
    let wide = wide(dir);
    // SAFETY: the directory path stays valid for the call.
    let handle = unsafe {
        FindFirstChangeNotificationW(
            PCWSTR(wide.as_ptr()),
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    };
    match handle {
        Ok(handle) if !handle.is_invalid() => Some(handle),
        Err(err) => {
            eprintln!("[wawona-windows-host] close watch start failed: {err}");
            None
        }
        _ => None,
    }
}

fn rearm_close_watch(handle: HANDLE) -> bool {
    #[cfg(test)]
    if FORCE_REARM_FAIL.load(Ordering::SeqCst) {
        return false;
    }
    // SAFETY: handle comes from FindFirstChangeNotificationW.
    unsafe { FindNextChangeNotification(handle).is_ok() }
}

fn close_watch_handle(handle: HANDLE) {
    // SAFETY: handle comes from FindFirstChangeNotificationW.
    unsafe {
        let _ = FindCloseChangeNotification(handle);
    }
}

fn consume_close_requests(session: &Path, tx: &Sender<u64>) {
    let close = close_dir(session);
    if reject_reparse(&close).is_err() {
        eprintln!("[wawona-windows-host] close directory is a reparse point");
        return;
    }
    let Ok(entries) = fs::read_dir(&close) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("req.") || !name.ends_with(".json") {
            continue;
        }
        match take_close_file(session, &path) {
            Ok(windows) => {
                for window_id in windows {
                    let _ = tx.send(window_id);
                }
            }
            Err(err) => {
                eprintln!("[wawona-windows-host] close request rejected: {err}");
            }
        }
    }
}

fn take_close_file(session: &Path, path: &Path) -> Result<Vec<u64>, String> {
    reject_reparse(path)?;
    let taken = path.with_extension("taken");
    if fs::rename(path, &taken).is_err() {
        return Err("close request could not be claimed".into());
    }
    let result = read_close_request(session, &taken);
    let _ = fs::remove_file(&taken);
    result
}

fn read_close_request(session: &Path, path: &Path) -> Result<Vec<u64>, String> {
    reject_reparse(path)?;
    let body = fs::read_to_string(path).map_err(|err| err.to_string())?;
    let request: CloseRequest =
        serde_json::from_str(&body).map_err(|_| "close request is malformed".to_string())?;
    let (host_pid, host_created) = host_identity();
    if request.host_pid != host_pid || request.host_created != host_created {
        return Err("close request host identity does not match".into());
    }
    let nonce = session_nonce();
    if nonce.is_empty() || request.nonce != nonce {
        return Err("close request session nonce does not match".into());
    }
    let owner = session.join("owner");
    if owner.exists() {
        reject_reparse(&owner)?;
    }
    if request.windows.is_empty() {
        return Err("close request has no windows".into());
    }
    Ok(request.windows)
}

pub fn write_close_request(
    session: &Path,
    host_pid: u32,
    host_created: u64,
    nonce: &str,
    windows: &[u64],
) -> Result<PathBuf, String> {
    let close = close_dir(session);
    fs::create_dir_all(&close).map_err(|err| err.to_string())?;
    reject_reparse(&close)?;
    let token = format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let body = serde_json::json!({
        "host_pid": host_pid,
        "host_created": host_created,
        "nonce": nonce,
        "windows": windows,
    })
    .to_string();
    let dest = close.join(format!("req.{token}.json"));
    write_atomic(
        &close,
        dest.file_name().unwrap().to_str().unwrap(),
        &format!("req.{token}"),
        body.as_bytes(),
    )?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wawona-identity-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn wait_published(publisher: &Publisher, generation: u64) {
        let started = Instant::now();
        while publisher.published.load(Ordering::SeqCst) < generation
            && started.elapsed() < Duration::from_secs(2)
        {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn empty_snapshot() -> Snapshot {
        let (host_pid, host_created) = host_identity();
        Snapshot {
            generation: 0,
            host_pid,
            host_created,
            clients: Vec::new(),
            windows: Vec::new(),
        }
    }

    #[test]
    fn unchanged_snapshot_writes_once() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("once");
        let publisher = Publisher::open(dir.clone());
        publisher.submit(empty_snapshot());
        wait_published(&publisher, 1);
        assert_eq!(publisher.writes.load(Ordering::SeqCst), 1);
        publisher.submit(empty_snapshot());
        thread::sleep(Duration::from_millis(50));
        assert_eq!(publisher.writes.load(Ordering::SeqCst), 1);
        let body = fs::read_to_string(dir.join("clients.json")).unwrap();
        assert!(body.contains("\"generation\":1"));
        publisher.stop_and_join();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_generation_replaces_failed_publication() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("newer");
        fs::create_dir(dir.join("clients.json")).unwrap();
        let publisher = Publisher::open(dir.clone());
        publisher.submit(empty_snapshot());
        let started = Instant::now();
        while publisher.error.lock().unwrap().is_none()
            && started.elapsed() < Duration::from_secs(2)
        {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(publisher.error.lock().unwrap().is_some());
        fs::remove_dir(dir.join("clients.json")).unwrap();
        let mut next = empty_snapshot();
        next.clients.push(ClientRow {
            id: 1,
            peer_pid: 9,
            peer_created: 3,
        });
        publisher.submit(next);
        wait_published(&publisher, 2);
        let body = fs::read_to_string(dir.join("clients.json")).unwrap();
        assert!(body.contains("\"generation\":2"));
        assert!(body.contains("\"peer_pid\":9"));
        let status: PublishStatus =
            serde_json::from_str(&fs::read_to_string(dir.join("clients.status")).unwrap()).unwrap();
        assert_eq!(status.published, 2);
        assert!(status.error.is_none());
        publisher.stop_and_join();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn publication_failure_is_bounded_and_visible() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("fail");
        fs::create_dir(dir.join("clients.json")).unwrap();
        let publisher = Publisher::open(dir.clone());
        publisher.submit(empty_snapshot());
        let started = Instant::now();
        while publisher.error.lock().unwrap().is_none()
            && started.elapsed() < Duration::from_secs(3)
        {
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(Duration::from_millis(800));
        let writes = publisher.writes.load(Ordering::SeqCst);
        assert_eq!(writes, 0);
        let status: PublishStatus =
            serde_json::from_str(&fs::read_to_string(dir.join("clients.status")).unwrap()).unwrap();
        assert_eq!(status.submitted, 1);
        assert_eq!(status.published, 0);
        assert!(status.error.is_some());
        publisher.stop_and_join();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn shutdown_does_not_lose_the_stop_wake() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("stop");
        let publisher = Publisher::open(dir.clone());
        let started = Instant::now();
        publisher.stop_and_join();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(publisher.finished.load(Ordering::SeqCst));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn scoped_close_request_is_accepted() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("close-ok");
        std::env::set_var("WWN_MACHINE_NONCE", "nonce-ok");
        let (pid, created) = host_identity();
        write_close_request(&dir, pid, created, "nonce-ok", &[7]).unwrap();
        let inbox = CloseInbox::start(&dir);
        let started = Instant::now();
        let mut windows = Vec::new();
        while windows.is_empty() && started.elapsed() < Duration::from_secs(2) {
            windows = inbox.drain();
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(windows, vec![7]);
        inbox.stop();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn malformed_and_unscoped_close_requests_are_rejected() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("close-bad");
        std::env::set_var("WWN_MACHINE_NONCE", "nonce-bad");
        fs::create_dir_all(dir.join("close")).unwrap();
        fs::write(dir.join("close").join("req.bad.json"), "not-json").unwrap();
        let (pid, created) = host_identity();
        write_close_request(&dir, pid.wrapping_add(1), created, "nonce-bad", &[3]).unwrap();
        write_close_request(&dir, pid, created, "other-nonce", &[4]).unwrap();
        let inbox = CloseInbox::start(&dir);
        thread::sleep(Duration::from_millis(300));
        assert!(inbox.drain().is_empty());
        inbox.stop();
        let leftover: Vec<_> = fs::read_dir(dir.join("close"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
            .collect();
        assert!(leftover.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn watcher_start_failure_uses_fallback() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("watch-fail");
        std::env::set_var("WWN_MACHINE_NONCE", "nonce-watch");
        FORCE_WATCH_FAIL.store(true, Ordering::SeqCst);
        let inbox = CloseInbox::start(&dir);
        let (pid, created) = host_identity();
        write_close_request(&dir, pid, created, "nonce-watch", &[11]).unwrap();
        let started = Instant::now();
        let mut windows = Vec::new();
        while windows.is_empty() && started.elapsed() < Duration::from_secs(2) {
            windows = inbox.drain();
            thread::sleep(Duration::from_millis(20));
        }
        FORCE_WATCH_FAIL.store(false, Ordering::SeqCst);
        assert_eq!(windows, vec![11]);
        inbox.stop();
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rearm_failure_does_not_drop_the_next_request() {
        let _guard = TEST_LOCK.lock().unwrap();
        let dir = temp_dir("rearm");
        std::env::set_var("WWN_MACHINE_NONCE", "nonce-rearm");
        let inbox = CloseInbox::start(&dir);
        let (pid, created) = host_identity();
        write_close_request(&dir, pid, created, "nonce-rearm", &[1]).unwrap();
        let started = Instant::now();
        let mut first = Vec::new();
        while first.is_empty() && started.elapsed() < Duration::from_secs(2) {
            first = inbox.drain();
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(first, vec![1]);
        FORCE_REARM_FAIL.store(true, Ordering::SeqCst);
        write_close_request(&dir, pid, created, "nonce-rearm", &[2]).unwrap();
        let started = Instant::now();
        let mut second = Vec::new();
        while second.is_empty() && started.elapsed() < Duration::from_secs(2) {
            second = inbox.drain();
            thread::sleep(Duration::from_millis(20));
        }
        FORCE_REARM_FAIL.store(false, Ordering::SeqCst);
        assert_eq!(second, vec![2]);
        inbox.stop();
        let _ = fs::remove_dir_all(dir);
    }
}
