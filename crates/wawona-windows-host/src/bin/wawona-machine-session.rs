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
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow,
    };

    pub fn json_string(text: &str) -> String {
        let mut out = String::from("\"");
        for ch in text.chars() {
            match ch {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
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
                "--runtime" => runtime = Some(PathBuf::from(args.next().ok_or("--runtime needs a path")?)),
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
            return Err("machine id may contain only letters, digits, dot, underscore, and hyphen".into());
        }
        Ok(())
    }

    fn parse_decoration(value: &str) -> Result<&'static str, String> {
        match value {
            "default" => Ok("default"),
            "csd" => Ok("csd"),
            "ssd" => Ok("ssd"),
            other => Err(format!("decoration must be default, csd, or ssd, not {other}")),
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
        decoration: String,
        runtime: PathBuf,
        display: String,
        stop: PathBuf,
    }

    fn write_record(record: &Record) -> Result<(), String> {
        fs::create_dir_all(store_dir()).map_err(|err| err.to_string())?;
        let body = format!(
            "id={}\npid={}\ndecoration={}\nruntime={}\ndisplay={}\nstop={}\n",
            record.id,
            record.pid,
            record.decoration,
            record.runtime.display(),
            record.display,
            record.stop.display()
        );
        fs::write(record_path(&record.id), body).map_err(|err| err.to_string())
    }

    fn read_record(id: &str) -> Result<Option<Record>, String> {
        let path = record_path(id);
        if !path.exists() {
            return Ok(None);
        }
        let body = fs::read_to_string(&path).map_err(|err| err.to_string())?;
        let mut id_value = String::new();
        let mut pid = 0u32;
        let mut decoration = String::new();
        let mut runtime = PathBuf::new();
        let mut display = String::new();
        let mut stop = PathBuf::new();
        for line in body.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key {
                "id" => id_value = value.to_string(),
                "pid" => pid = value.parse().map_err(|err| format!("pid: {err}"))?,
                "decoration" => decoration = value.to_string(),
                "runtime" => runtime = PathBuf::from(value),
                "display" => display = value.to_string(),
                "stop" => stop = PathBuf::from(value),
                _ => {}
            }
        }
        if id_value != id || pid == 0 {
            return Err("session record is incomplete".into());
        }
        Ok(Some(Record {
            id: id_value,
            pid,
            decoration,
            runtime,
            display,
            stop,
        }))
    }

    fn pid_alive(pid: u32) -> bool {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .is_some_and(|text| {
                text.lines().any(|line| {
                    line.split(',')
                        .nth(1)
                        .is_some_and(|field| field.trim_matches('"') == pid.to_string())
                })
            })
    }

    fn socket_path(record: &Record) -> PathBuf {
        record.runtime.join(&record.display)
    }

    fn reconcile(record: &Record) -> &'static str {
        if pid_alive(record.pid) && socket_path(record).exists() {
            "running"
        } else if pid_alive(record.pid) {
            "starting"
        } else {
            "exited"
        }
    }

    fn print_state(record: &Record, state: &str) {
        println!(
            "{{\"ok\":true,\"id\":{},\"state\":{},\"pid\":{},\"decoration\":{},\"runtime\":{},\"display\":{}}}",
            json_string(&record.id),
            json_string(state),
            record.pid,
            json_string(&record.decoration),
            json_string(&record.runtime.display().to_string()),
            json_string(&record.display)
        );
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
        fs::create_dir_all(&runtime).map_err(|err| err.to_string())?;
        let stop = runtime.join(format!("{id}.stop"));
        let _ = fs::remove_file(&stop);
        let policy = match decoration {
            "ssd" => "force-ssd",
            "csd" => "csd",
            _ => "auto",
        };
        let log = runtime.join(format!("{id}.host.log"));
        let log_file = fs::File::create(&log).map_err(|err| err.to_string())?;
        let child = Command::new(&host)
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
            .map_err(|err| format!("launch host: {err}"))?;
        let record = Record {
            id: id.to_string(),
            pid: child.id(),
            decoration: decoration.to_string(),
            runtime,
            display: display.to_string(),
            stop,
        };
        write_record(&record)?;
        let deadline = Instant::now() + Duration::from_secs(8);
        while Instant::now() < deadline {
            if !pid_alive(record.pid) {
                print_state(&record, "exited");
                return Ok(5);
            }
            if socket_path(&record).exists() {
                print_state(&record, "running");
                return Ok(0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        print_state(&record, "starting");
        Ok(5)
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
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, Some(&mut target_pid))
        };
        let current_thread = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
        unsafe {
            let _ = windows::Win32::System::Threading::AttachThreadInput(current_thread, foreground_thread, true);
            let _ = windows::Win32::System::Threading::AttachThreadInput(current_thread, target_thread, true);
        }
        let focused = unsafe { SetForegroundWindow(hwnd).as_bool() }
            || unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd };
        unsafe {
            let _ = windows::Win32::System::Threading::AttachThreadInput(current_thread, target_thread, false);
            let _ = windows::Win32::System::Threading::AttachThreadInput(current_thread, foreground_thread, false);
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
            WINDOW.with(|slot| *slot.borrow_mut() = Some(hwnd));
            return BOOL(0);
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
        if !pid_alive(record.pid) {
            let _ = fs::remove_file(record_path(id));
            print_state(&record, "exited");
            return Ok(0);
        }
        fs::write(&record.stop, b"stop").map_err(|err| err.to_string())?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !pid_alive(record.pid) {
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
