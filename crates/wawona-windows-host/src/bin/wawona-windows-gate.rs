//! Fail-closed Windows host gate. Starts the Smithay host and a lab client,
//! then asserts window, frames, resize, input, close, and a second client.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-windows-gate runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = gate::run() {
        eprintln!("wawona-windows-gate: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod gate {
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
        PostMessageW, SendMessageW, SetForegroundWindow, SetWindowPos, HWND_TOP, SWP_NOMOVE,
        SWP_NOZORDER, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_SETFOCUS,
    };

    pub fn run() -> Result<(), String> {
        let mut children = Children::default();
        let result = run_gate(&mut children);
        children.kill();
        result
    }

    #[derive(Default)]
    struct Children {
        host: Option<Child>,
        clients: Vec<Child>,
    }

    impl Children {
        fn kill(&mut self) {
            for client in &mut self.clients {
                let _ = client.kill();
            }
            if let Some(host) = &mut self.host {
                let _ = host.kill();
            }
        }
    }

    fn run_gate(children: &mut Children) -> Result<(), String> {
        let artifacts = artifact_dir();
        fs::create_dir_all(&artifacts).map_err(|err| err.to_string())?;
        let runtime = artifacts.join("runtime");
        fs::create_dir_all(&runtime).map_err(|err| err.to_string())?;
        let host_log = artifacts.join("host.log");
        let client_log = artifacts.join("client.log");
        let status = artifacts.join("client.status");
        let probe = artifacts.join("probe.txt");
        let capture = artifacts.join("capture");
        fs::create_dir_all(&capture).map_err(|err| err.to_string())?;

        let host_exe = sibling("wawona-windows-host.exe")?;
        let client_exe = sibling("wawona-wayland-client.exe")?;
        let display = format!("wayland-gate-{}", std::process::id());

        let host = spawn_logged(
            &host_exe,
            &[],
            &host_log,
            &[
                ("WWN_SMITHAY_RUNTIME", runtime.as_os_str()),
                ("WAYLAND_DISPLAY", display.as_ref()),
                ("XDG_RUNTIME_DIR", runtime.as_os_str()),
                ("WWN_ROOTLESS_PROBE", probe.as_os_str()),
                ("WAWONA_SHM_CAPTURE", capture.as_os_str()),
                ("WAWONA_XKB_DATAROOT", xkb_root().as_os_str()),
            ],
            &["XKB_CONFIG_ROOT"],
        )?;
        children.host = Some(host);
        let host_pid = children.host.as_ref().map_or(0, Child::id);
        wait_for_host_log(
            children.host.as_mut().ok_or("host was not started")?,
            &host_log,
            "smithay display",
            Duration::from_secs(30),
        )?;
        let host_text = fs::read_to_string(&host_log).map_err(|err| err.to_string())?;
        if !host_text.contains("output ") || !host_text.contains("refresh ") {
            return Err("host did not publish the monitor name and refresh".into());
        }

        let client = spawn_client(&client_exe, &client_log, &status, &runtime, &display)?;
        children.clients.push(client);
        let window = wait_for_window(host_pid, "Smithay client", Duration::from_secs(20))?;
        let first = wait_probe_advance(&probe, 0, Duration::from_secs(15))?;
        let later = wait_probe_advance(&probe, first, Duration::from_secs(10))?;
        if later <= first {
            return Err("frames did not advance".into());
        }
        wait_status(&status, Duration::from_secs(10), |fields| {
            fields.get("subsurface").map(String::as_str) == Some("1")
        })?;
        wait_capture_subsurface(&capture, Duration::from_secs(10))?;

        resize(window, 800, 600)?;
        wait_status(&status, Duration::from_secs(10), |fields| {
            let width = fields.get("width").and_then(|v| v.parse::<u32>().ok());
            let height = fields.get("height").and_then(|v| v.parse::<u32>().ok());
            width.is_some_and(|value| value != 640) && height.is_some_and(|value| value != 480)
        })?;

        focus(window);
        click(window)?;
        key(window, 0x41)?;
        wait_status(&status, Duration::from_secs(10), |fields| {
            fields
                .get("pointer")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0)
                > 0
                && fields
                    .get("key")
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(0)
                    == 30
        })?;

        // SAFETY: window belongs to the host process started by this gate.
        unsafe {
            PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0))
                .map_err(|err| err.to_string())?;
        }
        let client = children
            .clients
            .last_mut()
            .ok_or("first client was not started")?;
        wait_exit(client, Duration::from_secs(10))?;
        let host = children.host.as_mut().ok_or("host was not started")?;
        if host.try_wait().map_err(|err| err.to_string())?.is_some() {
            return Err("host exited when the first client closed".into());
        }

        let status2 = artifacts.join("client2.status");
        let client_log2 = artifacts.join("client2.log");
        let client2 = spawn_client(&client_exe, &client_log2, &status2, &runtime, &display)?;
        children.clients.push(client2);
        let _window2 = wait_for_window(host_pid, "Smithay client", Duration::from_secs(20))?;
        wait_status(&status2, Duration::from_secs(10), |fields| {
            fields
                .get("frames")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0)
                > 0
        })?;

        let capture_ok = fs::read_dir(&capture)
            .map_err(|err| err.to_string())?
            .flatten()
            .any(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("ppm"));
        if !capture_ok {
            return Err("no captured frame".into());
        }

        println!("wawona-windows-gate: pass");
        println!("artifacts {}", artifacts.display());
        Ok(())
    }

    fn artifact_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("WAWONA_GATE_ARTIFACTS") {
            return PathBuf::from(dir);
        }
        std::env::temp_dir().join(format!("wawona-windows-gate-{}", std::process::id()))
    }

    fn sibling(name: &str) -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|err| err.to_string())?;
        let path = exe.parent().ok_or("gate exe has no parent")?.join(name);
        if path.is_file() {
            Ok(path)
        } else {
            Err(format!("missing {}", path.display()))
        }
    }

    fn xkb_root() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let beside = dir.join("xkb");
                if beside.join("rules").is_dir() {
                    return beside;
                }
            }
        }
        let fallback = PathBuf::from("third_party/xkb");
        let absolute = fs::canonicalize(&fallback).unwrap_or(fallback);
        let text = absolute.to_string_lossy();
        match text.strip_prefix(r"\\?\") {
            Some(stripped) => PathBuf::from(stripped),
            None => absolute,
        }
    }

    fn spawn_logged(
        exe: &Path,
        args: &[&str],
        log: &Path,
        env: &[(&str, &std::ffi::OsStr)],
        remove: &[&str],
    ) -> Result<Child, String> {
        let file = fs::File::create(log).map_err(|err| err.to_string())?;
        let err_file = file.try_clone().map_err(|err| err.to_string())?;
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .stdout(Stdio::from(file))
            .stderr(Stdio::from(err_file));
        for key in remove {
            cmd.env_remove(key);
        }
        for (key, value) in env {
            cmd.env(key, value);
        }
        cmd.spawn()
            .map_err(|err| format!("spawn {}: {err}", exe.display()))
    }

    fn spawn_client(
        exe: &Path,
        log: &Path,
        status: &Path,
        runtime: &Path,
        display: &str,
    ) -> Result<Child, String> {
        let _ = fs::remove_file(status);
        spawn_logged(
            exe,
            &[],
            log,
            &[
                ("WAYLAND_DISPLAY", display.as_ref()),
                ("XDG_RUNTIME_DIR", runtime.as_os_str()),
                ("WAWONA_CLIENT_STATUS", status.as_os_str()),
            ],
            &[],
        )
    }

    fn wait_for_host_log(
        host: &mut Child,
        path: &Path,
        needle: &str,
        timeout: Duration,
    ) -> Result<(), String> {
        let start = Instant::now();
        let mut last_read = String::new();
        while start.elapsed() < timeout {
            match fs::read_to_string(path) {
                Ok(text) => {
                    if text.contains(needle) {
                        return Ok(());
                    }
                    last_read = text;
                }
                Err(err) => last_read = format!("host log unreadable: {err}"),
            }
            if let Some(status) = host.try_wait().map_err(|err| err.to_string())? {
                return Err(format!(
                    "host exited with {status} before {needle}\n{}",
                    tail(&last_read)
                ));
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(format!(
            "timed out waiting for {needle}\n{}",
            tail(&last_read)
        ))
    }

    fn tail(text: &str) -> String {
        let lines: Vec<&str> = text.lines().rev().take(40).collect();
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    }

    fn wait_capture_subsurface(dir: &Path, timeout: Duration) -> Result<(), String> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if capture_has_magenta(dir) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("captured frame has no subsurface pixels".into())
    }

    fn capture_has_magenta(dir: &Path) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("ppm") {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            if ppm_has_magenta(&bytes) {
                return true;
            }
        }
        false
    }

    fn ppm_has_magenta(bytes: &[u8]) -> bool {
        let Some(header_end) = ppm_header_end(bytes) else {
            return false;
        };
        bytes[header_end..]
            .as_chunks::<3>()
            .0
            .iter()
            .any(|px| px[0] > 240 && px[1] < 16 && px[2] > 240)
    }

    fn ppm_header_end(bytes: &[u8]) -> Option<usize> {
        let mut seen = 0;
        let mut start = 0;
        for (index, byte) in bytes.iter().enumerate() {
            if *byte != b'\n' {
                continue;
            }
            if bytes[start] != b'#' {
                seen += 1;
                if seen == 3 {
                    return Some(index + 1);
                }
            }
            start = index + 1;
        }
        None
    }

    fn wait_probe_advance(path: &Path, previous: u64, timeout: Duration) -> Result<u64, String> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(seq) = read_probe(path) {
                if seq > previous {
                    return Ok(seq);
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("probe frame_seq did not advance".into())
    }

    fn read_probe(path: &Path) -> Option<u64> {
        let text = fs::read_to_string(path).ok()?;
        text.lines().find_map(|line| {
            line.strip_prefix("frame_seq=")
                .and_then(|value| value.parse().ok())
        })
    }

    fn wait_status(
        path: &Path,
        timeout: Duration,
        mut ok: impl FnMut(&HashMap<String, String>) -> bool,
    ) -> Result<(), String> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Ok(text) = fs::read_to_string(path) {
                let mut fields = HashMap::new();
                for line in text.lines() {
                    if let Some((key, value)) = line.split_once('=') {
                        fields.insert(key.to_string(), value.to_string());
                    }
                }
                if ok(&fields) {
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        let last = fs::read_to_string(path).unwrap_or_else(|_| "missing".into());
        Err(format!(
            "timed out waiting for {}\n{}",
            path.display(),
            last.trim()
        ))
    }

    fn wait_exit(child: &mut Child, timeout: Duration) -> Result<(), String> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if child.try_wait().map_err(|err| err.to_string())?.is_some() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("client did not exit after close".into())
    }

    fn resize(hwnd: HWND, width: i32, height: i32) -> Result<(), String> {
        // SAFETY: hwnd was found as a visible host window.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER,
            )
            .map_err(|err| err.to_string())
        }
    }

    fn focus(hwnd: HWND) {
        // SAFETY: hwnd is the host window found by this gate.
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            SendMessageW(hwnd, WM_SETFOCUS, Some(WPARAM(0)), Some(LPARAM(0)));
        }
    }

    fn click(hwnd: HWND) -> Result<(), String> {
        let lparam = LPARAM(((40i32) << 16 | 0x28) as isize);
        // SAFETY: messages are posted to the host window found by this gate.
        unsafe {
            PostMessageW(Some(hwnd), WM_LBUTTONDOWN, WPARAM(1), lparam)
                .map_err(|err| err.to_string())?;
            PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), lparam)
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    fn key(hwnd: HWND, vk: u32) -> Result<(), String> {
        // SAFETY: messages are posted to the host window found by this gate.
        unsafe {
            PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(vk as usize), LPARAM(0))
                .map_err(|err| err.to_string())?;
            PostMessageW(Some(hwnd), WM_KEYUP, WPARAM(vk as usize), LPARAM(0))
                .map_err(|err| err.to_string())?;
        }
        Ok(())
    }

    fn wait_for_window(pid: u32, title_part: &str, timeout: Duration) -> Result<HWND, String> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(hwnd) = find_window(pid, title_part) {
                return Ok(hwnd);
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(format!("no window titled with {title_part}"))
    }

    fn find_window(pid: u32, title_part: &str) -> Option<HWND> {
        struct Search {
            pid: u32,
            title_part: String,
            found: Option<HWND>,
        }
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let search = &mut *(lparam.0 as *mut Search);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let mut window_pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&raw mut window_pid));
            if window_pid != search.pid {
                return BOOL(1);
            }
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.contains(&search.title_part) {
                let mut rect = RECT::default();
                let _ = GetWindowRect(hwnd, &raw mut rect);
                search.found = Some(hwnd);
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut search = Search {
            pid,
            title_part: title_part.to_string(),
            found: None,
        };
        // SAFETY: callback only writes into search, which stays alive for the call.
        unsafe {
            let _ = EnumWindows(Some(callback), LPARAM(&raw mut search as isize));
        }
        search.found
    }
}
