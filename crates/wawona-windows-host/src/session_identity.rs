//! Publish Wayland client identity for the machine-session CLI.
//!
//! The host records the OS peer pid from the accepted socket and the HWND of
//! each mapped toplevel owned by that client. The CLI matches a launched
//! application to that snapshot. Window titles are not identity.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

#[derive(Clone, Copy)]
pub struct ClientIdentity {
    pub peer_pid: u32,
    pub peer_created: u64,
}

#[derive(Serialize)]
struct Snapshot {
    host_pid: u32,
    host_created: u64,
    clients: Vec<ClientRow>,
    windows: Vec<WindowRow>,
}

#[derive(Serialize)]
struct ClientRow {
    id: u32,
    peer_pid: u32,
    peer_created: u64,
}

#[derive(Serialize)]
struct WindowRow {
    window_id: u64,
    client_id: u64,
    hwnd: isize,
    mapped: bool,
}

pub fn session_dir() -> Option<PathBuf> {
    std::env::var_os("WWN_MACHINE_LOCK")?;
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)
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

pub fn host_created() -> u64 {
    peer_created(unsafe { GetCurrentProcessId() })
}

pub fn publish(
    dir: &Path,
    clients: &HashMap<u32, ClientIdentity>,
    owners: &HashMap<u64, u64>,
    windows: &HashMap<u64, HWND>,
) {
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
    let snapshot = Snapshot {
        host_pid: unsafe { GetCurrentProcessId() },
        host_created: host_created(),
        clients: client_rows,
        windows: window_rows,
    };
    let Ok(body) = serde_json::to_vec(&snapshot) else {
        return;
    };
    let dest = dir.join("clients.json");
    let tmp = dir.join("clients.json.tmp");
    let Ok(mut file) = fs::File::create(&tmp) else {
        return;
    };
    if file.write_all(&body).is_err() || file.sync_all().is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    drop(file);
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

pub fn take_close_request(dir: &Path) -> Vec<u64> {
    let path = dir.join("app.close");
    let Ok(body) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let _ = fs::remove_file(&path);
    serde_json::from_str::<CloseRequest>(&body)
        .map(|request| request.windows)
        .unwrap_or_default()
}

#[derive(serde::Deserialize)]
struct CloseRequest {
    windows: Vec<u64>,
}
