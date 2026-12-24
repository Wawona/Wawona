//! Wawona Windows compositor host.
//!
//! The Smithay core owns the Wayland display. Each toplevel becomes a native
//! DWM window. The first window presents with D3D11. Later windows can use
//! GDI SHM. `--demo` still paints the bridge windows without a Wayland client.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-windows-host runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = run() {
        eprintln!("wawona-windows-host: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod bridge;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod decoration;
#[cfg(windows)]
mod demo;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod drop;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod gpu_capability;
#[cfg(windows)]
mod ime;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod ipc;
#[cfg(windows)]
mod present;
#[cfg(windows)]
mod session_identity;
#[cfg(windows)]
mod wayland;

#[cfg(windows)]
fn run() -> Result<(), String> {
    let mut demo = false;
    let mut present = std::env::var("WWN_WINDOWS_PRESENT").unwrap_or_else(|_| "auto".into());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--present" => present = args.next().ok_or("--present needs auto, gpu, or cpu")?,
            "-h" | "--help" => {
                eprintln!(
                    "usage: wawona-windows-host [--demo] [--present auto|gpu|cpu]\n\
                     Env: WWN_BRIDGE_CONTROL, WWN_BRIDGE_POOL, WWN_ROOTLESS_PROBE, WAWONA_SHM_CAPTURE"
                );
                return Ok(());
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if !matches!(present.as_str(), "auto" | "gpu" | "cpu") {
        return Err("--present must be auto, gpu, or cpu".into());
    }

    let root = runtime_dir();
    std::fs::create_dir_all(&root).map_err(|err| err.to_string())?;
    let control = std::env::var_os("WWN_BRIDGE_CONTROL")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("wawona-bridge.sock"));
    let pool = std::env::var_os("WWN_BRIDGE_POOL")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("wawona-bridge.pool"));
    let pool_size = wawona_bridge::DEFAULT_POOL_BYTES;
    let probe = std::env::var_os("WWN_ROOTLESS_PROBE").map(std::path::PathBuf::from);
    let capture = std::env::var_os("WAWONA_SHM_CAPTURE").map(std::path::PathBuf::from);

    let runtime = std::env::var_os("WWN_SMITHAY_RUNTIME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("smithay"));
    if std::env::var_os("WWN_MACHINE_LOCK").is_some() {
        require_machine_runtime(&runtime)?;
    } else {
        std::fs::create_dir_all(&runtime).map_err(|err| err.to_string())?;
    }
    std::env::set_var("XDG_RUNTIME_DIR", &runtime);
    let socket_name = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    if std::env::var_os("WWN_MACHINE_LOCK").is_some() && !display_basename(&socket_name) {
        return Err("Wayland display must be a single path basename".into());
    }
    hold_machine_lock(&runtime)?;
    let xkb = find_xkb_root().ok_or("xkb data not found beside the host or in third_party/xkb")?;
    // Smithay creates the seat keymap with libxkbcommon default includes.
    // The C runtime must see this path; SetEnvironmentVariable alone is not enough.
    std::env::set_var("WAWONA_XKB_DATAROOT", &xkb);
    wawona::core::input::xkb::publish_xkb_config_root(&xkb);
    eprintln!("[wawona-windows-host] xkb {}", xkb.display());
    eprintln!(
        "[wawona-windows-host] {}",
        gpu_capability::probe().summary()
    );

    let (tx, rx) = std::sync::mpsc::channel::<frame::HostEvent>();
    let input = input::queue();
    let _bridge = bridge::BridgeHost::spawn(control.clone(), pool.clone(), pool_size, tx.clone())?;
    if demo {
        demo::spawn(&control, &pool, pool_size);
        let mut desktop = desktop::Desktop::new(&present, probe, capture, input);
        return desktop.run(rx).map_err(|err| err.to_string());
    }

    if let Some(stop) = std::env::var_os("WWN_MACHINE_STOP") {
        eprintln!(
            "[wawona-windows-host] machine stop file {}",
            std::path::Path::new(&stop).display()
        );
    }
    eprintln!("[wawona-windows-host] starting smithay");
    let core = wawona::WawonaCore::new();
    let decoration_policy = decoration::HostDecorationPolicy::from_env();
    if decoration_policy == decoration::HostDecorationPolicy::ForceServer {
        // Shared machine contract: forceSSD. An explicit client request cannot override this.
        core.set_force_ssd(true);
    }
    eprintln!(
        "[wawona-windows-host] decoration policy {}",
        decoration_policy.label()
    );
    let output = desktop::primary_output();
    core.set_output_size(output.logical_width, output.logical_height, output.scale);
    core.set_output_details(&output.name, output.refresh_mhz);
    let (repeat_rate, repeat_delay) = desktop::keyboard_repeat();
    core.set_keyboard_repeat(repeat_rate, repeat_delay);
    eprintln!(
        "[wawona-windows-host] output {} {}x{} logical {}x{} physical scale {:.2} refresh {} mHz",
        output.name,
        output.logical_width,
        output.logical_height,
        output.physical_width,
        output.physical_height,
        output.scale,
        output.refresh_mhz
    );
    core.start(Some(socket_name.clone()))
        .map_err(|err| format!("smithay start: {err:?}"))?;
    if decoration_policy == decoration::HostDecorationPolicy::PreferServer {
        // start() restores PreferClient unless forceSSD is set. Prefer-server
        // still lets an explicit client set_mode win.
        core.set_prefer_server_decorations(true);
    }
    let socket = core.get_socket_path();
    eprintln!("[wawona-windows-host] smithay display {socket}");
    eprintln!(
        "[wawona-windows-host] WAYLAND_DISPLAY={socket_name} XDG_RUNTIME_DIR={}",
        runtime.display()
    );
    publish_machine_ready()?;

    watch_machine_stop();
    let mut desktop = desktop::Desktop::new(&present, probe, capture, input.clone());
    desktop.run_core(core, input).map_err(|err| err.to_string())
}

#[cfg(windows)]
fn display_basename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

#[cfg(windows)]
fn require_machine_runtime(runtime: &std::path::Path) -> Result<(), String> {
    use std::os::windows::fs::MetadataExt;
    let meta = std::fs::symlink_metadata(runtime).map_err(|err| err.to_string())?;
    if !meta.is_dir() {
        return Err("machine runtime is not a directory".into());
    }
    if meta.file_attributes() & 0x400 != 0 {
        return Err("machine runtime is a reparse point".into());
    }
    Ok(())
}

#[cfg(windows)]
fn hold_machine_lock(runtime: &std::path::Path) -> Result<(), String> {
    let Some(path) = std::env::var_os("WWN_MACHINE_LOCK") else {
        return Ok(());
    };
    use std::os::windows::fs::OpenOptionsExt;
    require_machine_runtime(runtime)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&path)
        .map_err(|err| {
            format!(
                "machine lock {}: {err}",
                std::path::Path::new(&path).display()
            )
        })?;
    MACHINE_LOCK
        .set(file)
        .map_err(|_| "machine lock was already held".to_string())?;
    Ok(())
}

#[cfg(windows)]
static MACHINE_LOCK: std::sync::OnceLock<std::fs::File> = std::sync::OnceLock::new();

#[cfg(windows)]
fn publish_machine_ready() -> Result<(), String> {
    let Some(path) = std::env::var_os("WWN_MACHINE_READY") else {
        return Ok(());
    };
    let nonce = std::env::var("WWN_MACHINE_NONCE").map_err(|_| "machine nonce missing")?;
    let pid = std::process::id();
    let created = process_created(pid).ok_or("machine process identity unavailable")?;
    let body = serde_json::json!({
        "pid": pid,
        "created": created,
        "nonce": nonce,
    });
    let text = serde_json::to_string(&body).map_err(|err| err.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|err| format!("machine ready: {err}"))?;
    use std::io::Write;
    file.write_all(text.as_bytes())
        .map_err(|err| format!("machine ready: {err}"))?;
    Ok(())
}

#[cfg(windows)]
fn process_created(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: the handle is closed before return, and the FILETIME outputs are local.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut exit_code = 0u32;
        let alive = GetExitCodeProcess(handle, &mut exit_code).is_ok() && exit_code == STILL_ACTIVE;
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

#[cfg(windows)]
fn watch_machine_stop() {
    let Some(path) = std::env::var_os("WWN_MACHINE_STOP") else {
        return;
    };
    let thread_id = unsafe { windows::Win32::System::Threading::GetCurrentThreadId() };
    std::thread::spawn(move || loop {
        if std::path::Path::new(&path).exists() {
            eprintln!("[wawona-windows-host] machine stop requested");
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    thread_id,
                    windows::Win32::UI::WindowsAndMessaging::WM_QUIT,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
            std::thread::sleep(std::time::Duration::from_secs(2));
            std::process::exit(0);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    });
}

#[cfg(windows)]
fn find_xkb_root() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Some(configured) = std::env::var_os("WAWONA_XKB_DATAROOT") {
        candidates.push(std::path::PathBuf::from(configured));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("xkb"));
            candidates.push(dir.join("share").join("xkb"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("third_party").join("xkb"));
        candidates.push(cwd.join("xkb"));
    }
    candidates.into_iter().find_map(|path| {
        if !path.join("rules").is_dir() {
            return None;
        }
        let absolute = std::fs::canonicalize(&path).unwrap_or(path);
        Some(without_verbatim_prefix(absolute))
    })
}

#[cfg(windows)]
fn without_verbatim_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    if let Some(stripped) = text.strip_prefix(r"\\?\UNC\") {
        return std::path::PathBuf::from(format!(r"\\{stripped}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(stripped) => std::path::PathBuf::from(stripped),
        None => path,
    }
}

#[cfg(windows)]
fn runtime_dir() -> std::path::PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return std::path::PathBuf::from(local).join("Wawona");
    }
    std::env::temp_dir().join("Wawona")
}
