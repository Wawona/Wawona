//! Publish Wayland client identity for the machine-session CLI.
//!
//! The host records the OS peer pid from the accepted socket and the HWND of
//! each mapped toplevel owned by that client. The CLI matches a launched
//! application to that snapshot. Window titles are not identity.
//!
//! Publication is event-driven. The render loop submits a snapshot only when
//! client or toplevel identity changes. A worker writes the latest coherent
//! generation off the render thread.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    MoveFileExW, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};

#[derive(Clone, Copy)]
pub struct ClientIdentity {
    pub peer_pid: u32,
    pub peer_created: u64,
}

#[derive(Clone, Serialize, PartialEq, Eq)]
struct Snapshot {
    host_pid: u32,
    host_created: u64,
    clients: Vec<ClientRow>,
    windows: Vec<WindowRow>,
}

#[derive(Clone, Serialize, PartialEq, Eq)]
struct ClientRow {
    id: u32,
    peer_pid: u32,
    peer_created: u64,
}

#[derive(Clone, Serialize, PartialEq, Eq)]
struct WindowRow {
    window_id: u64,
    client_id: u64,
    hwnd: isize,
    mapped: bool,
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
    thread: Mutex<Option<JoinHandle<()>>>,
}

static HOST: OnceLock<(u32, u64)> = OnceLock::new();
static PUBLISHER: OnceLock<Arc<Publisher>> = OnceLock::new();
static SESSION: OnceLock<PathBuf> = OnceLock::new();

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

pub fn start(dir: &Path) {
    let publisher = publisher(dir);
    let _ = publisher;
}

fn publisher(dir: &Path) -> Arc<Publisher> {
    PUBLISHER
        .get_or_init(|| {
            let shared = Arc::new(Publisher {
                dir: dir.to_path_buf(),
                pending: Mutex::new(None),
                wake: Condvar::new(),
                stop: AtomicBool::new(false),
                writes: AtomicU64::new(0),
                submitted: Mutex::new(None),
                generation: AtomicU64::new(0),
                thread: Mutex::new(None),
            });
            let worker = Arc::clone(&shared);
            let handle = thread::Builder::new()
                .name("wawona-identity".into())
                .spawn(move || worker.run())
                .expect("identity publisher thread");
            *shared.thread.lock().expect("identity thread slot") = Some(handle);
            shared
        })
        .clone()
}

impl Publisher {
    fn run(&self) {
        loop {
            let pending = {
                let mut slot = self.pending.lock().expect("identity pending");
                while slot.is_none() && !self.stop.load(Ordering::SeqCst) {
                    slot = self.wake.wait(slot).expect("identity wait");
                }
                if self.stop.load(Ordering::SeqCst) && slot.is_none() {
                    return;
                }
                slot.take()
            };
            let Some(pending) = pending else {
                continue;
            };
            if let Err(err) = write_atomic(&self.dir, pending.generation, &pending.body) {
                eprintln!("[wawona-windows-host] identity publish failed: {err}");
                let mut slot = self.pending.lock().expect("identity pending");
                if slot.is_none() {
                    *slot = Some(pending);
                }
                drop(slot);
                if self.stop.load(Ordering::SeqCst) {
                    return;
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            self.writes.fetch_add(1, Ordering::SeqCst);
            if self.stop.load(Ordering::SeqCst)
                && self.pending.lock().expect("identity pending").is_none()
            {
                return;
            }
        }
    }

    fn submit(&self, body: Vec<u8>) {
        let mut submitted = self.submitted.lock().expect("identity submitted");
        if submitted.as_ref() == Some(&body) {
            return;
        }
        *submitted = Some(body.clone());
        drop(submitted);
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mut slot = self.pending.lock().expect("identity pending");
        *slot = Some(Pending { generation, body });
        drop(slot);
        self.wake.notify_one();
    }
}

pub fn publish(
    dir: &Path,
    clients: &HashMap<u32, ClientIdentity>,
    owners: &HashMap<u64, u64>,
    windows: &HashMap<u64, HWND>,
) {
    let snapshot = build_snapshot(clients, owners, windows);
    let Ok(body) = serde_json::to_vec(&snapshot) else {
        eprintln!("[wawona-windows-host] identity snapshot serialize failed");
        return;
    };
    publisher(dir).submit(body);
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
    publisher.stop.store(true, Ordering::SeqCst);
    publisher.wake.notify_one();
    if let Some(handle) = publisher
        .thread
        .lock()
        .expect("identity thread slot")
        .take()
    {
        let _ = handle.join();
    }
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

fn write_atomic(dir: &Path, generation: u64, body: &[u8]) -> Result<(), String> {
    let dest = dir.join("clients.json");
    let mut tmp = dir.join(format!("clients.{}.{generation}.tmp", std::process::id()));
    let mut attempt = 0u32;
    let mut file = loop {
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break file,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists && attempt < 8 => {
                attempt += 1;
                tmp = dir.join(format!(
                    "clients.{}.{generation}.{attempt}.tmp",
                    std::process::id()
                ));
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

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub struct CloseWatch {
    handle: HANDLE,
}

// HANDLE is a raw pointer. The watch is used only from the window thread.
unsafe impl Send for CloseWatch {}

impl CloseWatch {
    pub fn start(dir: &Path) -> Option<Self> {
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
            Ok(handle) if !handle.is_invalid() => Some(Self { handle }),
            _ => None,
        }
    }

    pub fn handle(&self) -> HANDLE {
        self.handle
    }

    pub fn rearm(&self) -> bool {
        // SAFETY: handle comes from FindFirstChangeNotificationW.
        unsafe { FindNextChangeNotification(self.handle).is_ok() }
    }
}

impl Drop for CloseWatch {
    fn drop(&mut self) {
        // SAFETY: handle comes from FindFirstChangeNotificationW.
        unsafe {
            let _ = FindCloseChangeNotification(self.handle);
        }
    }
}

pub fn take_close_request(dir: &Path) -> Vec<u64> {
    let path = dir.join("app.close");
    let taken = dir.join("app.close.taken");
    if !path.exists() {
        return Vec::new();
    }
    if fs::rename(&path, &taken).is_err() {
        return Vec::new();
    }
    let body = match fs::read_to_string(&taken) {
        Ok(body) => body,
        Err(_) => {
            let _ = fs::rename(&taken, &path);
            return Vec::new();
        }
    };
    match serde_json::from_str::<CloseRequest>(&body) {
        Ok(request) => {
            let _ = fs::remove_file(&taken);
            request.windows
        }
        Err(_) => {
            eprintln!("[wawona-windows-host] app.close is not a close request");
            let _ = fs::remove_file(&taken);
            Vec::new()
        }
    }
}

#[derive(serde::Deserialize)]
struct CloseRequest {
    windows: Vec<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("wawona-identity-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn unchanged_snapshot_writes_once() {
        let dir = temp_dir("once");
        let clients = HashMap::new();
        let owners = HashMap::new();
        let windows = HashMap::new();
        publish(&dir, &clients, &owners, &windows);
        let started = Instant::now();
        while write_count() == 0 && started.elapsed() < Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        let first = write_count();
        assert_eq!(first, 1);
        publish(&dir, &clients, &owners, &windows);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(write_count(), first);
        let body = fs::read_to_string(dir.join("clients.json")).unwrap();
        assert!(body.contains("\"clients\":[]"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_close_request_is_consumed_without_windows() {
        let dir = temp_dir("close");
        fs::write(dir.join("app.close"), "not-json").unwrap();
        assert!(take_close_request(&dir).is_empty());
        assert!(!dir.join("app.close").exists());
        fs::write(dir.join("app.close"), "{\"windows\":[7]}").unwrap();
        assert_eq!(take_close_request(&dir), vec![7]);
        assert!(take_close_request(&dir).is_empty());
        let _ = fs::remove_dir_all(dir);
    }
}
