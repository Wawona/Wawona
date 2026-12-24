//! Machine session boundary for a local Windows Wayland host.
//!
//! Start launches `wawona-windows-host` inside a private session directory and
//! reports running only after the owned process publishes a readiness handshake.
//! SSH and other machine kinds are rejected.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-machine-session runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    match session::run() {
        Ok(code) => std::process::exit(code),
        Err(err) => {
            let body = serde_json::json!({ "ok": false, "error": err });
            println!("{body}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
mod session {
    use std::fs::{self, File};
    use std::io::Write;
    use std::mem::size_of;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use serde::{Deserialize, Serialize};
    use socket2::{Domain, SockAddr, Socket, Type};
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, SetHandleInformation, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, HWND, LPARAM,
    };
    use windows::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, MoveFileExW, BY_HANDLE_FILE_INFORMATION,
        MOVEFILE_REPLACE_EXISTING,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
        IsZoomed, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW, WM_CLOSE,
    };

    const STILL_ACTIVE: u32 = 259;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const OWNER_NAME: &str = "owner";
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            length: u32,
            flags: u32,
        ) -> i32;
    }

    pub fn run() -> Result<i32, String> {
        let mut args = std::env::args().skip(1);
        let command = args.next().ok_or("usage: start|launch|status|focus|stop")?;
        let mut id = None;
        let mut decoration = "default".to_string();
        let mut runtime = None;
        let mut host = None;
        let mut kind = "wayland".to_string();
        let mut display = "wayland-0".to_string();
        let mut exe = None;
        let mut app_args = Vec::new();
        let mut rest = false;
        while let Some(arg) = args.next() {
            if rest {
                app_args.push(arg);
                continue;
            }
            match arg.as_str() {
                "--" => rest = true,
                "--id" => id = Some(args.next().ok_or("--id needs a value")?),
                "--decoration" => {
                    decoration = args.next().ok_or("--decoration needs a value")?;
                }
                "--runtime" => {
                    runtime = Some(PathBuf::from(args.next().ok_or("--runtime needs a path")?))
                }
                "--host" => host = Some(PathBuf::from(args.next().ok_or("--host needs a path")?)),
                "--kind" => kind = args.next().ok_or("--kind needs a value")?,
                "--display" => display = args.next().ok_or("--display needs a value")?,
                "--exe" => exe = Some(PathBuf::from(args.next().ok_or("--exe needs a path")?)),
                other => return Err(format!("unknown argument {other}")),
            }
        }
        let id = id.ok_or("--id is required")?;
        validate_id(&id)?;
        if kind != "wayland" {
            print_json(&serde_json::json!({
                "ok": false,
                "id": id,
                "state": "unsupported",
                "kind": kind,
            }));
            return Ok(3);
        }
        let decoration = parse_decoration(&decoration)?;
        let _lock = lock_store()?;
        match command.as_str() {
            "start" => {
                validate_display(&display)?;
                start(&id, decoration, runtime, host, &display)
            }
            "launch" => launch(&id, exe, &app_args),
            "status" => status(&id),
            "focus" => focus(&id),
            "stop" => stop(&id),
            other => Err(format!("unknown command {other}")),
        }
    }

    fn validate_id(id: &str) -> Result<(), String> {
        if id.is_empty() || id.len() > 64 {
            return Err("machine id must be 1 to 64 characters".into());
        }
        if !id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        {
            return Err(
                "machine id may contain only letters, digits, dot, underscore, and hyphen".into(),
            );
        }
        Ok(())
    }

    fn validate_display(display: &str) -> Result<(), String> {
        if display.is_empty() || display.len() > 64 || display == "." || display == ".." {
            return Err("display must be a single path basename".into());
        }
        if !display
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        {
            return Err("display must be a single path basename".into());
        }
        Ok(())
    }

    fn parse_decoration(value: &str) -> Result<&'static str, String> {
        match value {
            "default" => Ok("default"),
            "csd" => Ok("csd"),
            "ssd" => Ok("ssd"),
            other => Err(format!(
                "decoration must be default, csd, or ssd, not {other}"
            )),
        }
    }

    fn store_dir() -> PathBuf {
        std::env::var_os("WWN_MACHINE_STORE")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("wawona-machine-sessions"))
    }

    fn record_path(id: &str) -> PathBuf {
        store_dir().join(format!("{id}.session"))
    }

    #[derive(Clone, Serialize, Deserialize)]
    struct Record {
        id: String,
        pid: u32,
        created: u64,
        decoration: String,
        runtime: String,
        session: String,
        volume: u32,
        index: u64,
        display: String,
        stop: String,
        ready: String,
        nonce: String,
        lock: String,
        log: String,
    }

    #[derive(Serialize, Deserialize)]
    struct Owner {
        id: String,
        nonce: String,
    }

    #[derive(Deserialize)]
    struct Ready {
        pid: u32,
        created: u64,
        nonce: String,
    }

    #[derive(Serialize, Deserialize)]
    struct AppRecord {
        pid: u32,
        created: u64,
        exe: String,
    }

    struct StoreLock {
        _file: File,
    }

    struct OwnedSession {
        parent: PathBuf,
        dir: PathBuf,
        volume: u32,
        index: u64,
        nonce: String,
    }

    fn lock_store() -> Result<StoreLock, String> {
        let store = store_dir();
        deny_reparse_chain(&store)?;
        fs::create_dir_all(&store).map_err(|err| err.to_string())?;
        deny_reparse_chain(&store)?;
        let path = store.join("store.lock");
        reject_reparse(&path)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .share_mode(0)
                .open(&path)
            {
                Ok(file) => return Ok(StoreLock { _file: file }),
                Err(err) if err.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
                    if Instant::now() >= deadline {
                        return Err("machine store is locked".into());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(err) => return Err(err.to_string()),
            }
        }
    }

    fn write_record(record: &Record) -> Result<(), String> {
        let store = store_dir();
        deny_reparse_chain(&store)?;
        fs::create_dir_all(&store).map_err(|err| err.to_string())?;
        let body = serde_json::to_string(record).map_err(|err| err.to_string())?;
        let dest = record_path(&record.id);
        reject_reparse(&dest)?;
        if dest.exists() {
            let existing = read_record(&record.id)?;
            if existing.is_none() {
                return Err("session record path exists and is not a session record".into());
            }
        }
        let tmp = store.join(format!("{}.{}.tmp", record.id, random_hex(8)?));
        reject_reparse(&tmp)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|err| err.to_string())?;
        file.write_all(format!("{body}\n").as_bytes())
            .map_err(|err| err.to_string())?;
        file.sync_all().map_err(|err| err.to_string())?;
        drop(file);
        let tmp_wide = wide(&tmp);
        let dest_wide = wide(&dest);
        let flags = if dest.exists() {
            MOVEFILE_REPLACE_EXISTING
        } else {
            Default::default()
        };
        // SAFETY: both paths are NUL-terminated UTF-16 and the temp file is complete.
        let moved =
            unsafe { MoveFileExW(PCWSTR(tmp_wide.as_ptr()), PCWSTR(dest_wide.as_ptr()), flags) };
        if moved.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(moved.unwrap_err().to_string());
        }
        Ok(())
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn read_record(id: &str) -> Result<Option<Record>, String> {
        let path = record_path(id);
        if !path.exists() {
            return Ok(None);
        }
        reject_reparse(&path)?;
        if path.is_dir() {
            return Err("session record path is a directory".into());
        }
        let body = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        let record: Record = serde_json::from_str(&body)
            .map_err(|err| format!("session record is invalid: {err}"))?;
        if record.id != id
            || record.pid == 0
            || record.created == 0
            || record.nonce.is_empty()
            || record.runtime.is_empty()
            || record.session.is_empty()
            || record.display.is_empty()
            || record.index == 0
        {
            return Err("session record is incomplete".into());
        }
        validate_display(&record.display)?;
        Ok(Some(record))
    }

    fn process_created(pid: u32) -> Option<u64> {
        // SAFETY: the handle is closed before return, and the FILETIME outputs are local.
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut exit_code = 0u32;
            let alive =
                GetExitCodeProcess(handle, &mut exit_code).is_ok() && exit_code == STILL_ACTIVE;
            let mut created = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            let times = GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user);
            let _ = CloseHandle(handle);
            if !alive || times.is_err() {
                return None;
            }
            Some(((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64)
        }
    }

    fn owns_process(record: &Record) -> bool {
        process_created(record.pid) == Some(record.created)
    }

    fn process_alive(pid: u32) -> bool {
        // SAFETY: the handle is closed before return.
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut exit_code = 0u32;
            let alive =
                GetExitCodeProcess(handle, &mut exit_code).is_ok() && exit_code == STILL_ACTIVE;
            let _ = CloseHandle(handle);
            alive
        }
    }

    fn session_path(record: &Record) -> PathBuf {
        PathBuf::from(&record.session)
    }

    fn socket_path(record: &Record) -> PathBuf {
        session_path(record).join(&record.display)
    }

    fn handshake_ready(record: &Record) -> bool {
        let Ok(body) = fs::read_to_string(&record.ready) else {
            return false;
        };
        let Ok(ready) = serde_json::from_str::<Ready>(&body) else {
            return false;
        };
        ready.pid == record.pid && ready.created == record.created && ready.nonce == record.nonce
    }

    fn reconcile(record: &Record) -> &'static str {
        if owns_process(record) && handshake_ready(record) && socket_connects(record) {
            "running"
        } else if owns_process(record) {
            "starting"
        } else {
            "exited"
        }
    }

    fn socket_connects(record: &Record) -> bool {
        connect_path(&socket_path(record))
    }

    fn connect_path(path: &Path) -> bool {
        let Ok(socket) = Socket::new(Domain::UNIX, Type::STREAM, None) else {
            return false;
        };
        let Ok(addr) = SockAddr::unix(path) else {
            return false;
        };
        if socket.set_nonblocking(true).is_err() {
            return false;
        }
        match socket.connect(&addr) {
            Ok(()) => true,
            Err(err)
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.raw_os_error() == Some(10035) =>
            {
                let deadline = Instant::now() + Duration::from_millis(200);
                while Instant::now() < deadline {
                    match socket.take_error() {
                        Ok(None) => {
                            if socket.peer_addr().is_ok() {
                                return true;
                            }
                        }
                        Ok(Some(_)) | Err(_) => return false,
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                false
            }
            Err(_) => false,
        }
    }

    fn print_json(value: &serde_json::Value) {
        println!("{value}");
    }

    fn print_state(record: &Record, state: &str) -> Result<(), String> {
        let app = app_status(record)?;
        print_json(&serde_json::json!({
            "ok": true,
            "id": record.id,
            "state": state,
            "host": state,
            "app": app.state,
            "pid": record.pid,
            "created": record.created,
            "app_pid": app.pid,
            "app_created": app.created,
            "app_client_id": app.client_id,
            "app_peer_pid": app.peer_pid,
            "app_window_id": app.window_id,
            "app_hwnd": app.hwnd,
            "identity_generation": app.identity_generation,
            "identity_error": app.identity_error,
            "decoration": record.decoration,
            "runtime": record.runtime,
            "session": record.session,
            "display": record.display,
        }));
        Ok(())
    }

    fn app_path(record: &Record) -> PathBuf {
        session_path(record).join("app.json")
    }

    fn read_app(record: &Record) -> Result<Option<AppRecord>, String> {
        match fs::read_to_string(app_path(record)) {
            Ok(body) => serde_json::from_str(&body)
                .map(Some)
                .map_err(|_| "application record is corrupt".to_string()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("application record: {err}")),
        }
    }

    fn app_alive(app: &AppRecord) -> bool {
        process_created(app.pid) == Some(app.created)
    }

    struct AppStatus {
        state: &'static str,
        pid: Option<u32>,
        created: Option<u64>,
        client_id: Option<u32>,
        peer_pid: Option<u32>,
        window_id: Option<u64>,
        hwnd: Option<isize>,
        identity_generation: Option<u64>,
        identity_error: Option<String>,
    }

    #[derive(Deserialize)]
    struct ClientSnapshot {
        generation: u64,
        host_pid: u32,
        host_created: u64,
        clients: Vec<SnapshotClient>,
        windows: Vec<SnapshotWindow>,
    }

    #[derive(Deserialize)]
    struct PublishStatus {
        host_pid: u32,
        host_created: u64,
        submitted: u64,
        published: u64,
        error: Option<String>,
    }

    #[derive(Deserialize)]
    struct SnapshotClient {
        id: u32,
        peer_pid: u32,
        peer_created: u64,
    }

    #[derive(Deserialize)]
    struct SnapshotWindow {
        window_id: u64,
        client_id: u64,
        hwnd: isize,
        mapped: bool,
    }

    struct MappedApp {
        client_id: u32,
        peer_pid: u32,
        window_id: u64,
        hwnd: HWND,
    }

    fn read_snapshot(record: &Record) -> Result<Option<ClientSnapshot>, String> {
        let path = session_path(record).join("clients.json");
        reject_reparse(&path)?;
        match fs::read_to_string(&path) {
            Ok(body) => {
                let snapshot: ClientSnapshot = serde_json::from_str(&body)
                    .map_err(|_| "client identity snapshot is corrupt".to_string())?;
                if snapshot.generation == 0 {
                    return Err("client identity snapshot is stale".into());
                }
                Ok(Some(snapshot))
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("client identity snapshot: {err}")),
        }
    }

    fn parent_pid(pid: u32) -> Option<u32> {
        // SAFETY: the snapshot handle is closed before return.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut found = None;
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    if entry.th32ProcessID == pid {
                        found = Some(entry.th32ParentProcessID);
                        break;
                    }
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
            found
        }
    }

    fn owned_peer(app: &AppRecord, peer_pid: u32, peer_created: u64) -> bool {
        if peer_pid == 0 || peer_created == 0 || !app_alive(app) {
            return false;
        }
        if process_created(peer_pid) != Some(peer_created) {
            return false;
        }
        if peer_pid == app.pid {
            return peer_created == app.created;
        }
        if peer_created < app.created {
            return false;
        }
        let mut current = peer_pid;
        for _ in 0..16 {
            let Some(parent) = parent_pid(current) else {
                return false;
            };
            if parent == 0 || parent == current {
                return false;
            }
            if parent == app.pid {
                return app_alive(app);
            }
            current = parent;
        }
        false
    }

    fn hwnd_owned_by_host(hwnd: HWND, host_pid: u32) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid = 0u32;
        // SAFETY: hwnd came from the host identity snapshot.
        unsafe {
            if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
                return false;
            }
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid == host_pid
    }

    fn read_publish_status(record: &Record) -> Result<Option<PublishStatus>, String> {
        let path = session_path(record).join("clients.status");
        reject_reparse(&path)?;
        match fs::read_to_string(&path) {
            Ok(body) => serde_json::from_str(&body)
                .map(Some)
                .map_err(|_| "client identity status is corrupt".to_string()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(format!("client identity status: {err}")),
        }
    }

    fn fresh_snapshot(record: &Record) -> Result<Option<ClientSnapshot>, String> {
        let Some(snapshot) = read_snapshot(record)? else {
            return Ok(None);
        };
        if snapshot.host_pid != record.pid || snapshot.host_created != record.created {
            return Err("client identity snapshot does not match the host".into());
        }
        let Some(status) = read_publish_status(record)? else {
            return Err("client identity status is missing".into());
        };
        if status.host_pid != record.pid || status.host_created != record.created {
            return Err("client identity status does not match the host".into());
        }
        if let Some(error) = status.error.filter(|text| !text.is_empty()) {
            return Err(format!("client identity publish failed: {error}"));
        }
        if status.published == 0
            || status.published != snapshot.generation
            || status.submitted != status.published
        {
            return Err("client identity snapshot is stale".into());
        }
        Ok(Some(snapshot))
    }

    fn mapped_app(record: &Record, app: &AppRecord) -> Result<Option<MappedApp>, String> {
        let Some(snapshot) = fresh_snapshot(record)? else {
            return Ok(None);
        };
        Ok(mapped_app_from_snapshot(record, app, &snapshot))
    }

    fn app_status(record: &Record) -> Result<AppStatus, String> {
        let Some(app) = read_app(record)? else {
            return Ok(AppStatus {
                state: "none",
                pid: None,
                created: None,
                client_id: None,
                peer_pid: None,
                window_id: None,
                hwnd: None,
                identity_generation: None,
                identity_error: None,
            });
        };
        if !app_alive(&app) {
            return Ok(AppStatus {
                state: "exited",
                pid: Some(app.pid),
                created: Some(app.created),
                client_id: None,
                peer_pid: None,
                window_id: None,
                hwnd: None,
                identity_generation: None,
                identity_error: None,
            });
        }
        let mut identity_generation = None;
        let mut identity_error = None;
        let mapped = if reconcile(record) == "running" {
            match mapped_app(record, &app) {
                Ok(mapped) => {
                    identity_generation = fresh_snapshot(record)
                        .ok()
                        .flatten()
                        .map(|snapshot| snapshot.generation);
                    mapped
                }
                Err(err) => {
                    identity_error = Some(err);
                    None
                }
            }
        } else {
            None
        };
        Ok(AppStatus {
            state: if mapped.is_some() {
                "running"
            } else {
                "starting"
            },
            pid: Some(app.pid),
            created: Some(app.created),
            client_id: mapped.as_ref().map(|item| item.client_id),
            peer_pid: mapped.as_ref().map(|item| item.peer_pid),
            window_id: mapped.as_ref().map(|item| item.window_id),
            hwnd: mapped.as_ref().map(|item| item.hwnd.0 as isize),
            identity_generation,
            identity_error,
        })
    }

    fn reject_reparse(path: &Path) -> Result<(), String> {
        match fs::symlink_metadata(path) {
            // Windows AF_UNIX sockets are reparse points, but they are not
            // name surrogates. Junctions and symlinks are directories or links.
            Ok(meta)
                if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
                    && (meta.is_dir() || meta.file_type().is_symlink()) =>
            {
                Err(format!("reparse path is not allowed: {}", path.display()))
            }
            Ok(_) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }

    fn deny_reparse_chain(path: &Path) -> Result<(), String> {
        for ancestor in path.ancestors() {
            if ancestor.as_os_str().is_empty() {
                continue;
            }
            // `\\?\C:` is a prefix, not a directory. Metadata on it fails.
            if ancestor
                .components()
                .all(|component| matches!(component, std::path::Component::Prefix(_)))
            {
                continue;
            }
            reject_reparse(ancestor)?;
        }
        Ok(())
    }

    fn canonical_parent(path: &Path) -> Result<PathBuf, String> {
        if path.as_os_str().is_empty() {
            return Err("runtime path is empty".into());
        }
        deny_reparse_chain(path)?;
        if path.exists() && !path.is_dir() {
            return Err("runtime is not a directory".into());
        }
        fs::create_dir_all(path).map_err(|err| err.to_string())?;
        deny_reparse_chain(path)?;
        let canonical = fs::canonicalize(path).map_err(|err| err.to_string())?;
        deny_reparse_chain(&canonical)?;
        let canonical = display_path(&canonical);
        if canonical.as_os_str().len() > 140 {
            return Err("runtime path is too long".into());
        }
        Ok(canonical)
    }

    fn display_path(path: &Path) -> PathBuf {
        let text = path.to_string_lossy();
        if let Some(stripped) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{stripped}"));
        }
        match text.strip_prefix(r"\\?\") {
            Some(stripped) => PathBuf::from(stripped),
            None => path.to_path_buf(),
        }
    }

    fn file_identity(path: &Path) -> Result<(u32, u64), String> {
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|err| err.to_string())?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the handle stays open for the call, and info is a local out parameter.
        unsafe {
            GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)
                .map_err(|err| err.to_string())?;
        }
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && path.is_dir() {
            return Err(format!("reparse path is not allowed: {}", path.display()));
        }
        let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
        if index == 0 {
            return Err("file identity is unavailable".into());
        }
        Ok((info.dwVolumeSerialNumber, index))
    }

    fn random_hex(bytes: usize) -> Result<String, String> {
        let mut buffer = vec![0u8; bytes];
        // SAFETY: buffer is writable for `bytes` and the system RNG does not retain it.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buffer.as_mut_ptr(),
                bytes as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            return Err("secure random generation failed".into());
        }
        Ok(buffer.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    fn create_owned_session(parent: &Path, id: &str) -> Result<OwnedSession, String> {
        for _ in 0..8 {
            let token = random_hex(16)?;
            let dir = parent.join(format!("{id}-{token}"));
            if dir.as_os_str().len() > 160 {
                return Err("session path is too long".into());
            }
            match fs::create_dir(&dir) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err.to_string()),
            }
            deny_reparse_chain(&dir)?;
            let (volume, index) = file_identity(&dir)?;
            let nonce = random_hex(16)?;
            let owner = Owner {
                id: id.to_string(),
                nonce: nonce.clone(),
            };
            let body = serde_json::to_string(&owner).map_err(|err| err.to_string())?;
            let owner_path = dir.join(OWNER_NAME);
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&owner_path)
                .map_err(|err| err.to_string())?;
            file.write_all(body.as_bytes())
                .map_err(|err| err.to_string())?;
            file.sync_all().map_err(|err| err.to_string())?;
            return Ok(OwnedSession {
                parent: display_path(parent),
                dir: display_path(&dir),
                volume,
                index,
                nonce,
            });
        }
        Err("could not allocate a private session directory".into())
    }

    fn verify_owned_session(record: &Record) -> Result<PathBuf, String> {
        let parent = PathBuf::from(&record.runtime);
        let session = PathBuf::from(&record.session);
        deny_reparse_chain(&parent)?;
        deny_reparse_chain(&session)?;
        let parent = fs::canonicalize(&parent).map_err(|err| err.to_string())?;
        let session = fs::canonicalize(&session).map_err(|err| err.to_string())?;
        let parent_text = parent.to_string_lossy();
        let session_text = session.to_string_lossy();
        let prefix = format!("{}\\", parent_text.trim_end_matches('\\'));
        if !session_text
            .to_ascii_lowercase()
            .starts_with(&prefix.to_ascii_lowercase())
        {
            return Err("session directory is outside the recorded runtime".into());
        }
        let (volume, index) = file_identity(&session)?;
        if volume != record.volume || index != record.index {
            return Err("session directory identity does not match the record".into());
        }
        let owner_path = session.join(OWNER_NAME);
        reject_reparse(&owner_path)?;
        let body = fs::read_to_string(&owner_path).map_err(|err| err.to_string())?;
        let owner: Owner = serde_json::from_str(&body)
            .map_err(|err| format!("session owner marker is invalid: {err}"))?;
        if owner.id != record.id || owner.nonce != record.nonce {
            return Err("session owner marker does not match the record".into());
        }
        Ok(display_path(&session))
    }

    fn create_new_file(path: &Path) -> Result<File, String> {
        reject_reparse(path)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|err| format!("{}: {err}", path.display()))
    }

    fn start(
        id: &str,
        decoration: &str,
        runtime: Option<PathBuf>,
        host: Option<PathBuf>,
        display: &str,
    ) -> Result<i32, String> {
        if record_path(id).is_dir() {
            // Persistence will fail after spawn. The spawned process is cleaned up then.
        } else if let Some(existing) = read_record(id)? {
            let state = reconcile(&existing);
            if state == "running" || state == "starting" {
                print_state(&existing, state)?;
                return Ok(4);
            }
            if process_alive(existing.pid) {
                return Err("session process identity does not match the record".into());
            }
            let session = verify_owned_session(&existing)?;
            remove_recorded_session(&existing, &session)?;
            let _ = fs::remove_file(record_path(id));
        }
        let parent = canonical_parent(&runtime.ok_or("start needs --runtime")?)?;
        let host = host.unwrap_or_else(default_host);
        reject_reparse(&host)?;
        if !host.is_file() {
            return Err(format!("host binary not found: {}", host.display()));
        }
        let owned = create_owned_session(&parent, id)?;
        let result = start_in_session(id, decoration, &host, display, &owned);
        if result.is_err() {
            let _ = remove_owned_dir(&owned, display);
        }
        result
    }

    fn start_in_session(
        id: &str,
        decoration: &str,
        host: &Path,
        display: &str,
        owned: &OwnedSession,
    ) -> Result<i32, String> {
        let session = &owned.dir;
        let socket = session.join(display);
        let wayland_lock = session.join(format!("{display}.lock"));
        let owner_lock = session.join("owner.lock");
        let stop = session.join("stop");
        let ready = session.join("ready");
        let log = session.join("host.log");
        for path in [&socket, &wayland_lock, &owner_lock, &stop, &ready, &log] {
            if path.exists() {
                return Err(format!("session path already exists: {}", path.display()));
            }
        }
        let policy = match decoration {
            "ssd" => "force-ssd",
            "csd" => "csd",
            _ => "auto",
        };
        let log_file = create_new_file(&log)?;
        let mut child = without_parent_stdio(|| {
            Command::new(host)
                .env("WWN_SMITHAY_RUNTIME", session)
                .env("XDG_RUNTIME_DIR", session)
                .env("WAYLAND_DISPLAY", display)
                .env("WWN_DECORATION_POLICY", policy)
                .env("WWN_MACHINE_STOP", &stop)
                .env("WWN_MACHINE_READY", &ready)
                .env("WWN_MACHINE_NONCE", &owned.nonce)
                .env("WWN_MACHINE_LOCK", &owner_lock)
                .env("WWN_BRIDGE_CONTROL", session.join("bridge.sock"))
                .env("WWN_BRIDGE_POOL", session.join("bridge.pool"))
                .env_remove("WWN_FORCE_SSD")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(log_file))
                .spawn()
                .map_err(|err| format!("launch host: {err}"))
        })?;
        let pid = child.id();
        let Some(created) = process_created(pid) else {
            cleanup_spawned(&mut child, &stop)?;
            return Err("host process identity was not available".into());
        };
        let record = Record {
            id: id.to_string(),
            pid,
            created,
            decoration: decoration.to_string(),
            runtime: owned.parent.display().to_string(),
            session: session.display().to_string(),
            volume: owned.volume,
            index: owned.index,
            display: display.to_string(),
            stop: stop.display().to_string(),
            ready: ready.display().to_string(),
            nonce: owned.nonce.clone(),
            lock: owner_lock.display().to_string(),
            log: log.display().to_string(),
        };
        if let Err(err) = write_record(&record) {
            cleanup_spawned(&mut child, &stop)?;
            return Err(err);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                let _ = child.wait();
                print_state(&record, "exited")?;
                return Ok(5);
            }
            if handshake_ready(&record) && socket_connects(&record) {
                print_state(&record, "running")?;
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "starting")?;
        Ok(5)
    }

    fn cleanup_spawned(child: &mut Child, stop: &Path) -> Result<(), String> {
        if let Ok(mut file) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(stop)
        {
            let _ = file.write_all(b"stop");
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(err) => return Err(err.to_string()),
            }
        }
        // This handle is the process start just spawned. Stop was ignored.
        child
            .kill()
            .map_err(|err| format!("spawned host did not exit: {err}"))?;
        child
            .wait()
            .map_err(|err| format!("spawned host did not exit: {err}"))?;
        Ok(())
    }

    fn remove_owned_dir(owned: &OwnedSession, display: &str) -> Result<(), String> {
        let (volume, index) = file_identity(&owned.dir)?;
        if volume != owned.volume || index != owned.index {
            return Err("session directory identity changed".into());
        }
        let owner_path = owned.dir.join(OWNER_NAME);
        let body = fs::read_to_string(&owner_path).unwrap_or_default();
        let owner: Owner = serde_json::from_str(&body).unwrap_or(Owner {
            id: String::new(),
            nonce: String::new(),
        });
        if owner.nonce != owned.nonce {
            return Err("session owner marker does not match".into());
        }
        for name in [
            "stop".to_string(),
            "ready".to_string(),
            "host.log".to_string(),
            "owner.lock".to_string(),
            "wwn.sock".to_string(),
            "bridge.sock".to_string(),
            "bridge.pool".to_string(),
            display.to_string(),
            format!("{display}.lock"),
            OWNER_NAME.to_string(),
        ] {
            let path = owned.dir.join(&name);
            if !path.exists() {
                continue;
            }
            reject_reparse(&path)?;
            if name == display && connect_path(&path) {
                return Err("session socket is still accepting connections".into());
            }
            if name.ends_with(".lock") || name == "owner.lock" {
                if fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .share_mode(0)
                    .open(&path)
                    .is_err()
                {
                    continue;
                }
            }
            let _ = fs::remove_file(&path);
        }
        let _ = fs::remove_dir(&owned.dir);
        Ok(())
    }

    fn without_parent_stdio<T>(spawn: impl FnOnce() -> T) -> T {
        fn set_inherit(handle: HANDLE, inherit: bool) {
            let flags = if inherit {
                HANDLE_FLAG_INHERIT
            } else {
                windows::Win32::Foundation::HANDLE_FLAGS(0)
            };
            // SAFETY: the standard handles belong to this process for the duration of spawn.
            unsafe {
                let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, flags);
            }
        }
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let stderr = std::io::stderr();
        let stdin = stdin.lock();
        let stdout = stdout.lock();
        let stderr = stderr.lock();
        let handles = [
            HANDLE(stdin.as_raw_handle()),
            HANDLE(stdout.as_raw_handle()),
            HANDLE(stderr.as_raw_handle()),
        ];
        for handle in handles {
            set_inherit(handle, false);
        }
        let result = spawn();
        for handle in handles {
            set_inherit(handle, true);
        }
        result
    }

    fn default_host() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|dir| dir.join("wawona-windows-host.exe")))
            .unwrap_or_else(|| PathBuf::from("wawona-windows-host.exe"))
    }

    fn launch(id: &str, exe: Option<PathBuf>, args: &[String]) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            return Err("machine is not running".into());
        };
        let session = verify_owned_session(&record)?;
        if reconcile(&record) != "running" {
            print_state(&record, reconcile(&record))?;
            return Ok(4);
        }
        if let Some(app) = read_app(&record)? {
            if app_alive(&app) {
                print_state(&record, "running")?;
                return Ok(4);
            }
        }
        let exe = exe.ok_or("launch needs --exe")?;
        reject_reparse(&exe)?;
        if !exe.is_file() {
            return Err(format!("application not found: {}", exe.display()));
        }
        let log = session.join("app.log");
        if log.exists() {
            reject_reparse(&log)?;
            fs::remove_file(&log).map_err(|err| err.to_string())?;
        }
        let log_file = create_new_file(&log)?;
        let mut child = without_parent_stdio(|| {
            Command::new(&exe)
                .args(args)
                .env("WAYLAND_DISPLAY", &record.display)
                .env("XDG_RUNTIME_DIR", &session)
                .env("WWN_SMITHAY_RUNTIME", &session)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(log_file))
                .spawn()
                .map_err(|err| format!("launch application: {err}"))
        })?;
        let pid = child.id();
        let Some(created) = process_created(pid) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err("application process identity was not available".into());
        };
        let app = AppRecord {
            pid,
            created,
            exe: exe.display().to_string(),
        };
        if let Err(err) = write_app(&session, &app) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                print_state(&record, "exited")?;
                return Ok(5);
            }
            if !app_alive(&app) {
                let _ = child.wait();
                print_state(&record, "running")?;
                return Ok(5);
            }
            if matches!(mapped_app(&record, &app), Ok(Some(_))) {
                print_state(&record, "running")?;
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "running")?;
        Ok(5)
    }

    fn write_app(session: &Path, app: &AppRecord) -> Result<(), String> {
        let dest = session.join("app.json");
        reject_reparse(&dest)?;
        let body = serde_json::to_string(app).map_err(|err| err.to_string())?;
        let tmp = session.join(format!("app.{}.tmp", random_hex(8)?));
        let mut file = create_new_file(&tmp)?;
        file.write_all(body.as_bytes())
            .map_err(|err| err.to_string())?;
        file.sync_all().map_err(|err| err.to_string())?;
        drop(file);
        let tmp_wide = wide(&tmp);
        let dest_wide = wide(&dest);
        let flags = if dest.exists() {
            MOVEFILE_REPLACE_EXISTING
        } else {
            Default::default()
        };
        // SAFETY: both paths are NUL-terminated UTF-16 and the temp file is complete.
        let moved =
            unsafe { MoveFileExW(PCWSTR(tmp_wide.as_ptr()), PCWSTR(dest_wide.as_ptr()), flags) };
        if moved.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(moved.unwrap_err().to_string());
        }
        Ok(())
    }

    fn write_close_request(record: &Record, window_id: u64) -> Result<PathBuf, String> {
        let session = session_path(record);
        let close = session.join("close");
        deny_reparse_chain(&session)?;
        fs::create_dir_all(&close).map_err(|err| err.to_string())?;
        reject_reparse(&close)?;
        let token = random_hex(8)?;
        let body = serde_json::json!({
            "host_pid": record.pid,
            "host_created": record.created,
            "nonce": record.nonce,
            "windows": [window_id],
        })
        .to_string();
        let tmp = close.join(format!("req.{token}.tmp"));
        let dest = close.join(format!("req.{token}.json"));
        reject_reparse(&tmp)?;
        reject_reparse(&dest)?;
        let mut file = create_new_file(&tmp)?;
        file.write_all(body.as_bytes())
            .map_err(|err| err.to_string())?;
        file.sync_all().map_err(|err| err.to_string())?;
        drop(file);
        let tmp_wide = wide(&tmp);
        let dest_wide = wide(&dest);
        // SAFETY: both paths are NUL-terminated UTF-16 and the temp file is complete.
        let moved = unsafe {
            MoveFileExW(
                PCWSTR(tmp_wide.as_ptr()),
                PCWSTR(dest_wide.as_ptr()),
                Default::default(),
            )
        };
        if moved.is_err() {
            let _ = fs::remove_file(&tmp);
            return Err(moved.unwrap_err().to_string());
        }
        Ok(dest)
    }

    fn published_snapshot(record: &Record) -> Result<Option<ClientSnapshot>, String> {
        let Some(snapshot) = read_snapshot(record)? else {
            return Ok(None);
        };
        if snapshot.host_pid != record.pid || snapshot.host_created != record.created {
            return Err("client identity snapshot does not match the host".into());
        }
        Ok(Some(snapshot))
    }

    fn mapped_app_from_snapshot(
        record: &Record,
        app: &AppRecord,
        snapshot: &ClientSnapshot,
    ) -> Option<MappedApp> {
        for client in &snapshot.clients {
            if !owned_peer(app, client.peer_pid, client.peer_created) {
                continue;
            }
            for window in &snapshot.windows {
                if window.client_id != u64::from(client.id) || !window.mapped {
                    continue;
                }
                let hwnd = HWND(window.hwnd as *mut _);
                if !hwnd_owned_by_host(hwnd, record.pid) {
                    continue;
                }
                return Some(MappedApp {
                    client_id: client.id,
                    peer_pid: client.peer_pid,
                    window_id: window.window_id,
                    hwnd,
                });
            }
        }
        None
    }

    fn mapped_app_for_close(record: &Record, app: &AppRecord) -> Result<Option<MappedApp>, String> {
        let deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match mapped_app(record, app) {
                Ok(mapped) => return Ok(mapped),
                Err(err) if Instant::now() >= deadline => {
                    if err.contains("stale") {
                        let Some(snapshot) = published_snapshot(record)? else {
                            return Ok(None);
                        };
                        return Ok(mapped_app_from_snapshot(record, app, &snapshot));
                    }
                    return Err(err);
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    fn request_app_close(record: &Record, app: &AppRecord) -> Result<(), String> {
        let Some(mapped) = mapped_app_for_close(record, app)? else {
            return Ok(());
        };
        let request = write_close_request(record, mapped.window_id)?;
        // The host also honors WM_CLOSE as xdg_toplevel.close for this HWND.
        // SAFETY: hwnd was verified to belong to the owned host process.
        unsafe {
            let _ = PostMessageW(
                Some(mapped.hwnd),
                WM_CLOSE,
                Default::default(),
                Default::default(),
            );
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if !request.exists() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("close request was not consumed".into())
    }

    fn owned_tree(app: &AppRecord) -> Vec<(u32, u64)> {
        let mut owned = vec![(app.pid, app.created)];
        // SAFETY: the snapshot handle is closed before return.
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return owned;
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut rows = Vec::new();
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    rows.push((entry.th32ProcessID, entry.th32ParentProcessID));
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
            for (pid, _) in rows {
                if pid == app.pid {
                    continue;
                }
                let Some(created) = process_created(pid) else {
                    continue;
                };
                if owned_peer(app, pid, created) {
                    owned.push((pid, created));
                }
            }
        }
        owned
    }

    fn terminate_verified(pid: u32, created: u64) -> Result<(), String> {
        if process_created(pid) != Some(created) {
            return Ok(());
        }
        // SAFETY: the handle is closed before return. Terminate only after the
        // pid and creation time still match the verified process.
        unsafe {
            let handle = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )
            .map_err(|err| format!("open owned process {pid}: {err}"))?;
            let mut stamp_created = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            let times = GetProcessTimes(
                handle,
                &mut stamp_created,
                &mut exit,
                &mut kernel,
                &mut user,
            );
            let stamp =
                ((stamp_created.dwHighDateTime as u64) << 32) | stamp_created.dwLowDateTime as u64;
            if times.is_err() || stamp != created {
                let _ = CloseHandle(handle);
                return Err(format!("owned process {pid} identity changed"));
            }
            let terminated = TerminateProcess(handle, 1);
            if terminated.is_err() && process_created(pid) == Some(created) {
                let _ = CloseHandle(handle);
                return Err(format!("terminate owned process {pid} failed"));
            }
            let waited = WaitForSingleObject(handle, 3000);
            let _ = CloseHandle(handle);
            if waited.0 != 0 || process_created(pid) == Some(created) {
                return Err(format!("owned process {pid} did not exit"));
            }
        }
        Ok(())
    }

    fn end_owned_app(record: &Record) -> Result<(), String> {
        let Some(app) = read_app(record)? else {
            return Ok(());
        };
        if !app_alive(&app) {
            return Ok(());
        }
        request_app_close(record, &app)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if !app_alive(&app) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if !app_alive(&app) {
            return Ok(());
        }
        for (pid, created) in owned_tree(&app) {
            terminate_verified(pid, created)?;
        }
        if app_alive(&app) {
            return Err("owned application is still running".into());
        }
        Ok(())
    }

    fn status(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            print_json(&serde_json::json!({
                "ok": true,
                "id": id,
                "state": "stopped",
                "host": "stopped",
                "app": "none",
            }));
            return Ok(0);
        };
        let state = reconcile(&record);
        print_state(&record, state)?;
        Ok(if state == "exited" { 5 } else { 0 })
    }

    fn focus(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            return Err("machine is not running".into());
        };
        if reconcile(&record) != "running" {
            print_state(&record, reconcile(&record))?;
            return Ok(4);
        }
        if !owns_process(&record) {
            print_state(&record, "exited")?;
            return Ok(4);
        }
        let app = app_status(&record)?;
        let hwnd = if app.state == "running" {
            app.hwnd.map(|raw| HWND(raw as *mut _))
        } else if app.state == "starting" {
            None
        } else {
            find_window(record.pid)
        };
        let Some(hwnd) = hwnd else {
            print_json(&serde_json::json!({
                "ok": false,
                "id": id,
                "state": "running",
                "host": "running",
                "app": app.state,
                "pid": record.pid,
                "error": "no window",
            }));
            return Ok(4);
        };
        // SAFETY: hwnd belongs to the owned session process.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else if !IsZoomed(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = windows::Win32::UI::WindowsAndMessaging::BringWindowToTop(hwnd);
        }
        // SAFETY: the position flags do not move or resize the window.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                hwnd,
                Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOP),
                0,
                0,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW,
            );
        }
        let foreground = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        let mut foreground_pid = 0u32;
        let foreground_thread =
            unsafe { GetWindowThreadProcessId(foreground, Some(&mut foreground_pid)) };
        let mut target_pid = 0u32;
        let target_thread = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut target_pid)) };
        let current_thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        // SAFETY: thread input is detached before return.
        unsafe {
            let _ = windows::Win32::System::Threading::AttachThreadInput(
                current_thread,
                foreground_thread,
                true,
            );
            let _ = windows::Win32::System::Threading::AttachThreadInput(
                current_thread,
                target_thread,
                true,
            );
        }
        let focused = unsafe { SetForegroundWindow(hwnd).as_bool() }
            || unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd };
        // SAFETY: this reverses the attach calls above.
        unsafe {
            let _ = windows::Win32::System::Threading::AttachThreadInput(
                current_thread,
                target_thread,
                false,
            );
            let _ = windows::Win32::System::Threading::AttachThreadInput(
                current_thread,
                foreground_thread,
                false,
            );
        }
        let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
        print_json(&serde_json::json!({
            "ok": focused,
            "id": id,
            "state": "running",
            "host": "running",
            "app": app.state,
            "pid": record.pid,
            "hwnd": hwnd.0 as isize,
            "foreground": unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize },
            "focused": focused,
            "zoomed": zoomed,
        }));
        Ok(if focused { 0 } else { 4 })
    }

    fn find_window(pid: u32) -> Option<HWND> {
        TARGET_PID.with(|slot| slot.set(pid));
        WINDOW.with(|slot| *slot.borrow_mut() = None);
        // SAFETY: EnumWindows calls enum_window with a live callback.
        unsafe {
            let _ = EnumWindows(Some(enum_window), LPARAM(0));
        }
        WINDOW.with(|slot| *slot.borrow())
    }

    thread_local! {
        static WINDOW: std::cell::RefCell<Option<HWND>> = const { std::cell::RefCell::new(None) };
        static TARGET_PID: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    unsafe extern "system" fn enum_window(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: pid is a local out parameter.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == TARGET_PID.with(|slot| slot.get()) && unsafe { IsWindowVisible(hwnd).as_bool() } {
            let mut title = [0u16; 128];
            let len = unsafe { GetWindowTextW(hwnd, &mut title) };
            let title = String::from_utf16_lossy(&title[..len.max(0) as usize]);
            let preferred = title.starts_with("Wawona");
            let empty = WINDOW.with(|slot| slot.borrow().is_none());
            if preferred || empty {
                WINDOW.with(|slot| *slot.borrow_mut() = Some(hwnd));
            }
            if preferred {
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    fn stop(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            print_json(&serde_json::json!({
                "ok": true,
                "id": id,
                "state": "stopped",
                "host": "stopped",
                "app": "none",
            }));
            return Ok(0);
        };
        let session = verify_owned_session(&record)?;
        if !owns_process(&record) {
            if process_alive(record.pid) {
                return Err("session process identity does not match the record".into());
            }
            end_owned_app(&record)?;
            remove_recorded_session(&record, &session)?;
            let _ = fs::remove_file(record_path(id));
            print_state(&record, "exited")?;
            return Ok(0);
        }
        end_owned_app(&record)?;
        let stop = session.join("stop");
        reject_reparse(&stop)?;
        // The session directory is exclusively owned. A previous stop attempt
        // may have left this marker. Do not create or replace a path outside it.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&stop)
            .map_err(|err| err.to_string())?;
        file.write_all(b"stop").map_err(|err| err.to_string())?;
        drop(file);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                remove_recorded_session(&record, &session)?;
                let _ = fs::remove_file(record_path(id));
                print_state(&record, "stopped")?;
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "running")?;
        Ok(6)
    }

    fn wait_unlocked(path: &Path) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match fs::OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(path)
            {
                Ok(_) => return Ok(()),
                Err(err) if err.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
                    if Instant::now() >= deadline {
                        return Err("session lock is still held".into());
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(err) => return Err(err.to_string()),
            }
        }
    }

    fn remove_recorded_session(record: &Record, session: &Path) -> Result<(), String> {
        verify_owned_session(record)?;
        for name in [
            "stop",
            "ready",
            "host.log",
            "owner.lock",
            "wwn.sock",
            "bridge.sock",
            "bridge.pool",
            "app.json",
            "app.log",
            "app.close",
            "clients.json",
            "clients.json.tmp",
            "clients.status",
            record.display.as_str(),
        ] {
            let path = session.join(name);
            if path.exists() {
                reject_reparse(&path)?;
                if (name == record.display || name == "wwn.sock" || name == "bridge.sock")
                    && connect_path(&path)
                {
                    return Err("session socket is still accepting connections".into());
                }
                if name == "owner.lock" || name.ends_with(".lock") {
                    wait_unlocked(&path)?;
                }
                fs::remove_file(&path).map_err(|err| err.to_string())?;
            }
        }
        if let Ok(entries) = fs::read_dir(session) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if (name.starts_with("clients.") && name.ends_with(".tmp"))
                    || name.starts_with("clients.status.")
                    || name == "app.close.taken"
                {
                    let path = entry.path();
                    reject_reparse(&path)?;
                    fs::remove_file(&path).map_err(|err| err.to_string())?;
                }
            }
        }
        let close = session.join("close");
        if close.exists() {
            reject_reparse(&close)?;
            if let Ok(entries) = fs::read_dir(&close) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    reject_reparse(&path)?;
                    fs::remove_file(&path).map_err(|err| err.to_string())?;
                }
            }
            fs::remove_dir(&close).map_err(|err| err.to_string())?;
        }
        let wayland_lock = session.join(format!("{}.lock", record.display));
        if wayland_lock.exists() {
            reject_reparse(&wayland_lock)?;
            wait_unlocked(&wayland_lock)?;
            fs::remove_file(&wayland_lock).map_err(|err| err.to_string())?;
        }
        let owner = session.join(OWNER_NAME);
        if owner.exists() {
            reject_reparse(&owner)?;
            fs::remove_file(&owner).map_err(|err| err.to_string())?;
        }
        fs::remove_dir(session).map_err(|err| err.to_string())?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::validate_display;

        #[test]
        fn display_rejects_path_components() {
            assert!(validate_display("wayland-0").is_ok());
            assert!(validate_display("..\\escape").is_err());
            assert!(validate_display("../escape").is_err());
            assert!(validate_display("C:\\tmp\\wayland-0").is_err());
            assert!(validate_display("dir/wayland-0").is_err());
            assert!(validate_display("..").is_err());
        }
    }
}
