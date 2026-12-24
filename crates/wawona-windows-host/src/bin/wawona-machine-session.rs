//! Machine session boundary for a local Windows Wayland host.
//!
//! Start launches `wawona-windows-host` and reports running only after the
//! owned process publishes a readiness handshake. SSH and other machine kinds
//! are rejected.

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
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use serde::{Deserialize, Serialize};
    use socket2::{Domain, SockAddr, Socket, Type};
    use windows::core::{BOOL, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, SetHandleInformation, FILETIME, HANDLE, HANDLE_FLAG_INHERIT, HWND, LPARAM,
    };
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    const STILL_ACTIVE: u32 = 259;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    const ERROR_SHARING_VIOLATION: i32 = 32;

    pub fn run() -> Result<i32, String> {
        let mut args = std::env::args().skip(1);
        let command = args.next().ok_or("usage: start|status|focus|stop")?;
        let mut id = None;
        let mut decoration = "default".to_string();
        let mut runtime = None;
        let mut host = None;
        let mut kind = "wayland".to_string();
        let mut display = "wayland-0".to_string();
        while let Some(arg) = args.next() {
            match arg.as_str() {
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
        display: String,
        stop: String,
        ready: String,
        nonce: String,
        lock: String,
    }

    #[derive(Deserialize)]
    struct Ready {
        pid: u32,
        created: u64,
        nonce: String,
    }

    struct StoreLock {
        _file: File,
    }

    fn lock_store() -> Result<StoreLock, String> {
        fs::create_dir_all(store_dir()).map_err(|err| err.to_string())?;
        let path = store_dir().join("store.lock");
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
        fs::create_dir_all(store_dir()).map_err(|err| err.to_string())?;
        let body = serde_json::to_string(record).map_err(|err| err.to_string())?;
        let dest = record_path(&record.id);
        let tmp = store_dir().join(format!("{}.session.tmp", record.id));
        fs::write(&tmp, format!("{body}\n")).map_err(|err| err.to_string())?;
        let tmp_wide: Vec<u16> = tmp
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let dest_wide: Vec<u16> = dest
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: both paths are NUL-terminated UTF-16 and the temp file is complete.
        unsafe {
            MoveFileExW(
                PCWSTR(tmp_wide.as_ptr()),
                PCWSTR(dest_wide.as_ptr()),
                MOVEFILE_REPLACE_EXISTING,
            )
            .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    fn read_record(id: &str) -> Result<Option<Record>, String> {
        let path = record_path(id);
        if !path.exists() {
            return Ok(None);
        }
        reject_reparse(&path)?;
        let body = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        let record: Record = serde_json::from_str(&body)
            .map_err(|err| format!("session record is invalid: {err}"))?;
        if record.id != id
            || record.pid == 0
            || record.created == 0
            || record.nonce.is_empty()
            || record.runtime.is_empty()
            || record.display.is_empty()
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

    fn runtime_path(record: &Record) -> PathBuf {
        PathBuf::from(&record.runtime)
    }

    fn socket_path(record: &Record) -> PathBuf {
        runtime_path(record).join(&record.display)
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

    fn print_state(record: &Record, state: &str) {
        print_json(&serde_json::json!({
            "ok": true,
            "id": record.id,
            "state": state,
            "pid": record.pid,
            "created": record.created,
            "decoration": record.decoration,
            "runtime": record.runtime,
            "display": record.display,
        }));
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

    fn canonical_runtime(path: &Path) -> Result<PathBuf, String> {
        if path.as_os_str().is_empty() {
            return Err("runtime path is empty".into());
        }
        reject_reparse(path)?;
        if path.exists() && !path.is_dir() {
            return Err("runtime is not a directory".into());
        }
        fs::create_dir_all(path).map_err(|err| err.to_string())?;
        reject_reparse(path)?;
        let canonical = fs::canonicalize(path).map_err(|err| err.to_string())?;
        reject_reparse(&canonical)?;
        if canonical.as_os_str().len() > 180 {
            return Err("runtime path is too long".into());
        }
        Ok(canonical)
    }

    fn same_runtime(left: &str, right: &Path) -> bool {
        let left = PathBuf::from(left);
        let left = fs::canonicalize(&left).unwrap_or(left);
        let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }

    fn inside_runtime(runtime: &Path, path: &Path) -> bool {
        let Ok(runtime) = fs::canonicalize(runtime) else {
            return false;
        };
        let parent = path.parent().unwrap_or(path);
        let Ok(parent) = fs::canonicalize(parent) else {
            return false;
        };
        parent
            .to_string_lossy()
            .eq_ignore_ascii_case(&runtime.to_string_lossy())
    }

    fn scan_records() -> Result<Vec<Record>, String> {
        let mut records = Vec::new();
        let entries = match fs::read_dir(store_dir()) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(records),
            Err(err) => return Err(err.to_string()),
        };
        for entry in entries {
            let entry = entry.map_err(|err| err.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("session") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                return Err("session record name is invalid".into());
            };
            if let Some(record) = read_record(stem)? {
                records.push(record);
            }
        }
        Ok(records)
    }

    fn runtime_owned_elsewhere(id: &str, runtime: &Path) -> Result<bool, String> {
        Ok(scan_records()?.into_iter().any(|other| {
            other.id != id && same_runtime(&other.runtime, runtime) && owns_process(&other)
        }))
    }

    fn refuse_existing(path: &Path, label: &str) -> Result<(), String> {
        reject_reparse(path)?;
        if path.exists() {
            return Err(format!("{label} already exists"));
        }
        Ok(())
    }

    fn lock_available(path: &Path) -> Result<(), String> {
        reject_reparse(path)?;
        if !path.exists() {
            return Ok(());
        }
        match fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(path)
        {
            Ok(file) => {
                drop(file);
                Ok(())
            }
            Err(err) if err.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
                Err("session lock is held".into())
            }
            Err(err) => Err(err.to_string()),
        }
    }

    fn clear_own_marker(path: &Path) -> Result<(), String> {
        reject_reparse(path)?;
        if path.exists() {
            fs::remove_file(path).map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    fn start(
        id: &str,
        decoration: &str,
        runtime: Option<PathBuf>,
        host: Option<PathBuf>,
        display: &str,
    ) -> Result<i32, String> {
        if let Some(existing) = read_record(id)? {
            let state = reconcile(&existing);
            if state == "running" || state == "starting" {
                print_state(&existing, state);
                return Ok(4);
            }
        }
        let runtime = canonical_runtime(&runtime.ok_or("start needs --runtime")?)?;
        let host = host.unwrap_or_else(default_host);
        if !host.is_file() {
            return Err(format!("host binary not found: {}", host.display()));
        }
        if runtime_owned_elsewhere(id, &runtime)? {
            return Err("runtime is already owned by another session".into());
        }
        let socket = runtime.join(display);
        let wayland_lock = runtime.join(format!("{display}.lock"));
        let owner_lock = runtime.join(format!("{id}.owner.lock"));
        let stop = runtime.join(format!("{id}.stop"));
        let ready = runtime.join(format!("{id}.ready"));
        refuse_existing(&socket, "wayland socket")?;
        refuse_existing(&wayland_lock, "wayland lock")?;
        lock_available(&owner_lock)?;
        clear_own_marker(&stop)?;
        clear_own_marker(&ready)?;
        let nonce = new_nonce();
        let policy = match decoration {
            "ssd" => "force-ssd",
            "csd" => "csd",
            _ => "auto",
        };
        let log = runtime.join(format!("{id}.host.log"));
        let log_file = File::create(&log).map_err(|err| err.to_string())?;
        let mut child = without_parent_stdio(|| {
            Command::new(&host)
                .env("WWN_SMITHAY_RUNTIME", &runtime)
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("WAYLAND_DISPLAY", display)
                .env("WWN_DECORATION_POLICY", policy)
                .env("WWN_MACHINE_STOP", &stop)
                .env("WWN_MACHINE_READY", &ready)
                .env("WWN_MACHINE_NONCE", &nonce)
                .env("WWN_MACHINE_LOCK", &owner_lock)
                .env_remove("WWN_FORCE_SSD")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(log_file))
                .spawn()
                .map_err(|err| format!("launch host: {err}"))
        })?;
        let pid = child.id();
        let Some(created) = process_created(pid) else {
            cleanup_child(&mut child, &stop)?;
            return Err("host process identity was not available".into());
        };
        let record = Record {
            id: id.to_string(),
            pid,
            created,
            decoration: decoration.to_string(),
            runtime: runtime.display().to_string(),
            display: display.to_string(),
            stop: stop.display().to_string(),
            ready: ready.display().to_string(),
            nonce,
            lock: owner_lock.display().to_string(),
        };
        if let Err(err) = write_record(&record) {
            cleanup_child(&mut child, &stop)?;
            return Err(err);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                let _ = child.wait();
                print_state(&record, "exited");
                return Ok(5);
            }
            if handshake_ready(&record) && socket_connects(&record) {
                print_state(&record, "running");
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "starting");
        Ok(5)
    }

    fn cleanup_child(child: &mut Child, stop: &Path) -> Result<(), String> {
        fs::write(stop, b"stop").map_err(|err| format!("stop file: {err}"))?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return Ok(()),
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(err) => return Err(err.to_string()),
            }
        }
        Err("host did not exit after failed session persistence".into())
    }

    fn new_nonce() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        format!(
            "{:x}{:x}{:x}",
            std::process::id(),
            process_created(std::process::id()).unwrap_or(0),
            nanos
        )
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

    fn status(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            print_json(&serde_json::json!({ "ok": true, "id": id, "state": "stopped" }));
            return Ok(0);
        };
        let state = reconcile(&record);
        print_state(&record, state);
        Ok(if state == "exited" { 5 } else { 0 })
    }

    fn focus(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            return Err("machine is not running".into());
        };
        if reconcile(&record) != "running" {
            print_state(&record, reconcile(&record));
            return Ok(4);
        }
        if !owns_process(&record) {
            print_state(&record, "exited");
            return Ok(4);
        }
        let hwnd = find_window(record.pid);
        let Some(hwnd) = hwnd else {
            print_json(&serde_json::json!({
                "ok": false,
                "id": id,
                "state": "running",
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
        let foreground_thread = unsafe {
            GetWindowThreadProcessId(foreground, Some(&mut foreground_pid))
        };
        let mut target_pid = 0u32;
        let target_thread = unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut target_pid))
        };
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

    fn owned_session_path(record: &Record, path: &str, name: &str) -> Result<PathBuf, String> {
        let runtime = runtime_path(record);
        let expected = runtime.join(name);
        let actual = PathBuf::from(path);
        if actual != expected || !inside_runtime(&runtime, &actual) {
            return Err("session path does not belong to this machine".into());
        }
        reject_reparse(&actual)?;
        Ok(actual)
    }

    fn stop(id: &str) -> Result<i32, String> {
        let Some(record) = read_record(id)? else {
            print_json(&serde_json::json!({ "ok": true, "id": id, "state": "stopped" }));
            return Ok(0);
        };
        let runtime = canonical_existing(&runtime_path(&record))?;
        if !same_runtime(&record.runtime, &runtime) {
            return Err("session runtime identity does not match the record".into());
        }
        let stop = owned_session_path(&record, &record.stop, &format!("{id}.stop"))?;
        if !owns_process(&record) {
            if process_alive(record.pid) {
                return Err("session process identity does not match the record".into());
            }
            remove_owned_session_files(&record)?;
            let _ = fs::remove_file(record_path(id));
            print_state(&record, "exited");
            return Ok(0);
        }
        fs::write(&stop, b"stop").map_err(|err| err.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                remove_owned_session_files(&record)?;
                let _ = fs::remove_file(record_path(id));
                print_state(&record, "stopped");
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "running");
        Ok(6)
    }

    fn canonical_existing(path: &Path) -> Result<PathBuf, String> {
        reject_reparse(path)?;
        fs::canonicalize(path).map_err(|err| err.to_string())
    }

    fn remove_owned_session_files(record: &Record) -> Result<(), String> {
        let runtime = runtime_path(record);
        for (path, name) in [
            (&record.stop, format!("{}.stop", record.id)),
            (&record.ready, format!("{}.ready", record.id)),
        ] {
            let path = owned_session_path(record, path, &name)?;
            if path.exists() {
                fs::remove_file(&path).map_err(|err| err.to_string())?;
            }
        }
        let socket = runtime.join(&record.display);
        let wayland_lock = runtime.join(format!("{}.lock", record.display));
        let owner_lock =
            owned_session_path(record, &record.lock, &format!("{}.owner.lock", record.id))?;
        // Leave a socket that still accepts a connection. It is not ours to remove.
        if socket.exists() && !connect_path(&socket) && inside_runtime(&runtime, &socket) {
            reject_reparse(&socket)?;
            fs::remove_file(&socket).map_err(|err| err.to_string())?;
        }
        for path in [wayland_lock, owner_lock] {
            if path.exists() && inside_runtime(&runtime, &path) {
                reject_reparse(&path)?;
                // The host releases the kernel lock when it exits. A sharing
                // violation means another process still holds the file.
                if fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .share_mode(0)
                    .open(&path)
                    .is_ok()
                {
                    let _ = fs::remove_file(&path);
                }
            }
        }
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
