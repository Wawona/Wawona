//! Machine session boundary for a local Windows Wayland host.
//!
//! Start launches `wawona-windows-host` and reports running only after the
//! Wayland socket exists. SSH and other machine kinds are rejected.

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
            println!("{{\"ok\":false,\"error\":{}}}", session::json_string(&err));
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
mod session {
    use std::fs;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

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
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
    };

    const STILL_ACTIVE: u32 = 259;

    pub fn json_string(text: &str) -> String {
        let mut out = String::from("\"");
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                _ => out.push(ch),
            }
        }
        out.push('"');
        out
    }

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
            println!(
                "{{\"ok\":false,\"id\":{},\"state\":\"unsupported\",\"kind\":{}}}",
                json_string(&id),
                json_string(&kind)
            );
            return Ok(3);
        }
        let decoration = parse_decoration(&decoration)?;
        let _lock = lock_store()?;
        match command.as_str() {
            "start" => start(&id, decoration, runtime, host, &display),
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

    #[derive(Clone)]
    struct Record {
        id: String,
        pid: u32,
        created: u64,
        decoration: String,
        runtime: PathBuf,
        display: String,
        stop: PathBuf,
    }

    struct StoreLock {
        path: PathBuf,
    }

    impl Drop for StoreLock {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn lock_store() -> Result<StoreLock, String> {
        fs::create_dir_all(store_dir()).map_err(|err| err.to_string())?;
        let path = store_dir().join("store.lock");
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    use std::io::Write;
                    let pid = std::process::id();
                    let created = process_created(pid).unwrap_or(0);
                    let _ = writeln!(file, "{pid} {created}");
                    return Ok(StoreLock { path });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    if stale_lock(&path) {
                        let _ = fs::remove_file(&path);
                        continue;
                    }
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
        let body = format!(
            "{{\"id\":{},\"pid\":{},\"created\":{},\"decoration\":{},\"runtime\":{},\"display\":{},\"stop\":{}}}\n",
            json_string(&record.id),
            record.pid,
            record.created,
            json_string(&record.decoration),
            json_string(&record.runtime.display().to_string()),
            json_string(&record.display),
            json_string(&record.stop.display().to_string())
        );
        let dest = record_path(&record.id);
        let tmp = store_dir().join(format!("{}.session.tmp", record.id));
        fs::write(&tmp, body).map_err(|err| err.to_string())?;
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

    fn json_string_field(body: &str, key: &str) -> Option<String> {
        let needle = format!("\"{key}\":");
        let start = body.find(&needle)? + needle.len();
        let rest = body[start..].trim_start();
        let stripped = rest.strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = stripped.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    other => out.push(other),
                },
                other => out.push(other),
            }
        }
        None
    }

    fn json_field<'a>(body: &'a str, key: &str) -> Option<&'a str> {
        let needle = format!("\"{key}\":");
        let start = body.find(&needle)? + needle.len();
        let rest = body[start..].trim_start();
        if rest.starts_with('"') {
            None
        } else {
            let end = rest
                .find(|ch: char| ch == ',' || ch == '}')
                .unwrap_or(rest.len());
            Some(rest[..end].trim())
        }
    }

    fn read_record(id: &str) -> Result<Option<Record>, String> {
        let path = record_path(id);
        if !path.exists() {
            return Ok(None);
        }
        let body = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        let id_value = json_string_field(&body, "id").unwrap_or_default();
        let pid = json_field(&body, "pid")
            .ok_or("session record is incomplete")?
            .parse()
            .map_err(|err| format!("pid: {err}"))?;
        let created = json_field(&body, "created")
            .ok_or("session record is incomplete")?
            .parse()
            .map_err(|err| format!("created: {err}"))?;
        let decoration = json_string_field(&body, "decoration").unwrap_or_default();
        let runtime = PathBuf::from(json_string_field(&body, "runtime").unwrap_or_default());
        let display = json_string_field(&body, "display").unwrap_or_default();
        let stop = PathBuf::from(json_string_field(&body, "stop").unwrap_or_default());
        if id_value != id || pid == 0 || created == 0 {
            return Err("session record is incomplete".into());
        }
        Ok(Some(Record {
            id: id_value,
            pid,
            created,
            decoration,
            runtime,
            display,
            stop,
        }))
    }

    fn stale_lock(path: &PathBuf) -> bool {
        let Ok(body) = fs::read_to_string(path) else {
            return false;
        };
        let mut parts = body.split_whitespace();
        let Some(pid) = parts.next().and_then(|value| value.parse::<u32>().ok()) else {
            // A lock that was just created may not have its identity written yet.
            return lock_is_old(path);
        };
        let Some(created) = parts.next().and_then(|value| value.parse::<u64>().ok()) else {
            return process_created(pid).is_none() && lock_is_old(path);
        };
        process_created(pid) != Some(created)
    }

    fn lock_is_old(path: &PathBuf) -> bool {
        let Ok(meta) = fs::metadata(path) else {
            return false;
        };
        let Ok(modified) = meta.modified() else {
            return false;
        };
        modified
            .elapsed()
            .map(|age| age > Duration::from_secs(2))
            .unwrap_or(false)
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

    fn socket_path(record: &Record) -> PathBuf {
        record.runtime.join(&record.display)
    }

    fn reconcile(record: &Record) -> &'static str {
        if owns_process(record) && socket_ready(record) && socket_connects(record) {
            "running"
        } else if owns_process(record) {
            "starting"
        } else {
            "exited"
        }
    }

    fn socket_connects(record: &Record) -> bool {
        let Ok(socket) = Socket::new(Domain::UNIX, Type::STREAM, None) else {
            return false;
        };
        let Ok(addr) = SockAddr::unix(socket_path(record)) else {
            return false;
        };
        // A blocking connect on a leftover socket can stall the session command.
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
                            // A completed nonblocking connect reports no pending error
                            // once the socket is writable.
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

    fn socket_ready(record: &Record) -> bool {
        let socket = socket_path(record);
        let Ok(meta) = fs::metadata(&socket) else {
            return false;
        };
        let Ok(modified) = meta.modified() else {
            return false;
        };
        let Some(started) = filetime_to_system(record.created) else {
            return false;
        };
        // A leftover socket from an earlier process is not readiness for this pid.
        modified >= started
    }

    fn filetime_to_system(created: u64) -> Option<std::time::SystemTime> {
        const UNIX_EPOCH_FILETIME: u64 = 116_444_736_000_000_000;
        let unix_100ns = created.checked_sub(UNIX_EPOCH_FILETIME)?;
        std::time::UNIX_EPOCH.checked_add(Duration::from_nanos(unix_100ns.saturating_mul(100)))
    }

    fn print_state(record: &Record, state: &str) {
        println!(
            "{{\"ok\":true,\"id\":{},\"state\":{},\"pid\":{},\"created\":{},\"decoration\":{},\"runtime\":{},\"display\":{}}}",
            json_string(&record.id),
            json_string(state),
            record.pid,
            record.created,
            json_string(&record.decoration),
            json_string(&record.runtime.display().to_string()),
            json_string(&record.display)
        );
    }

    fn runtime_owned_elsewhere(id: &str, runtime: &std::path::Path) -> bool {
        fs::read_dir(store_dir())
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .any(|entry| {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("session") {
                    return false;
                }
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    return false;
                };
                read_record(stem).ok().flatten().is_some_and(|other| {
                    other.id != id && other.runtime == runtime && owns_process(&other)
                })
            })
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
        let runtime = runtime.ok_or("start needs --runtime")?;
        let host = host.unwrap_or_else(default_host);
        if !host.is_file() {
            return Err(format!("host binary not found: {}", host.display()));
        }
        if runtime_owned_elsewhere(id, &runtime) {
            return Err("runtime is already owned by another session".into());
        }
        fs::create_dir_all(&runtime).map_err(|err| err.to_string())?;
        let socket = runtime.join(display);
        if socket.exists() {
            let owned_elsewhere = fs::read_dir(store_dir())
                .ok()
                .into_iter()
                .flatten()
                .flatten()
                .any(|entry| {
                    let path = entry.path();
                    if path.extension().and_then(|ext| ext.to_str()) != Some("session") {
                        return false;
                    }
                    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                        return false;
                    };
                    read_record(stem).ok().flatten().is_some_and(|other| {
                        other.id != id && other.runtime == runtime && owns_process(&other)
                    })
                });
            if owned_elsewhere {
                return Err("runtime is already owned by another session".into());
            }
            let _ = fs::remove_file(&socket);
            let _ = fs::remove_file(runtime.join(format!("{display}.lock")));
        }
        let stop = runtime.join(format!("{id}.stop"));
        let _ = fs::remove_file(&stop);
        let policy = match decoration {
            "ssd" => "force-ssd",
            "csd" => "csd",
            _ => "auto",
        };
        let log = runtime.join(format!("{id}.host.log"));
        let log_file = fs::File::create(&log).map_err(|err| err.to_string())?;
        let child = without_parent_stdio(|| {
            Command::new(&host)
                .env("WWN_SMITHAY_RUNTIME", &runtime)
                .env("XDG_RUNTIME_DIR", &runtime)
                .env("WAYLAND_DISPLAY", display)
                .env("WWN_DECORATION_POLICY", policy)
                .env("WWN_MACHINE_STOP", &stop)
                .env_remove("WWN_FORCE_SSD")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::from(log_file))
                .spawn()
                .map_err(|err| format!("launch host: {err}"))
        })?;
        let pid = child.id();
        drop(child);
        let Some(created) = process_created(pid) else {
            let _ = fs::write(&stop, b"stop");
            return Err("host process identity was not available".into());
        };
        let record = Record {
            id: id.to_string(),
            pid,
            created,
            decoration: decoration.to_string(),
            runtime,
            display: display.to_string(),
            stop,
        };
        if let Err(err) = write_record(&record) {
            let _ = fs::write(&record.stop, b"stop");
            return Err(err);
        }
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                print_state(&record, "exited");
                return Ok(5);
            }
            if socket_ready(&record) && socket_connects(&record) {
                print_state(&record, "running");
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "starting");
        Ok(5)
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
            println!(
                "{{\"ok\":true,\"id\":{},\"state\":\"stopped\"}}",
                json_string(id)
            );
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
            println!(
                "{{\"ok\":false,\"id\":{},\"state\":\"running\",\"pid\":{},\"error\":\"no window\"}}",
                json_string(id),
                record.pid
            );
            return Ok(4);
        };
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::SW_RESTORE,
            );
            let _ = windows::Win32::UI::WindowsAndMessaging::BringWindowToTop(hwnd);
        }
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
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                foreground,
                Some(&mut foreground_pid),
            )
        };
        let mut target_pid = 0u32;
        let target_thread = unsafe {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                hwnd,
                Some(&mut target_pid),
            )
        };
        let current_thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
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
        println!(
            "{{\"ok\":{},\"id\":{},\"state\":\"running\",\"pid\":{},\"hwnd\":{},\"foreground\":{},\"focused\":{}}}",
            if focused { "true" } else { "false" },
            json_string(id),
            record.pid,
            hwnd.0 as isize,
            unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow().0 as isize },
            if focused { "true" } else { "false" }
        );
        Ok(if focused { 0 } else { 4 })
    }

    fn find_window(pid: u32) -> Option<HWND> {
        TARGET_PID.with(|slot| slot.set(pid));
        WINDOW.with(|slot| *slot.borrow_mut() = None);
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
            println!(
                "{{\"ok\":true,\"id\":{},\"state\":\"stopped\"}}",
                json_string(id)
            );
            return Ok(0);
        };
        if !owns_process(&record) {
            if process_alive(record.pid) {
                return Err("session process identity does not match the record".into());
            }
            let _ = fs::remove_file(record_path(id));
            print_state(&record, "exited");
            return Ok(0);
        }
        let expected_stop = record.runtime.join(format!("{id}.stop"));
        if record.stop != expected_stop {
            return Err("session stop path does not belong to this machine".into());
        }
        fs::write(&record.stop, b"stop").map_err(|err| err.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !owns_process(&record) {
                let _ = fs::remove_file(record_path(id));
                let _ = fs::remove_file(&record.stop);
                print_state(&record, "stopped");
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "running");
        Ok(6)
    }
}
