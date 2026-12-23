//! Wawona Windows compositor host.
//!
//! Guests commit Wayland SHM through the bridge. Each surface becomes a native
//! DWM window. Surface 1 presents with D3D11. Surface 2 presents with GDI SHM.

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
mod demo;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod input;
#[cfg(windows)]
mod ipc;
#[cfg(windows)]
mod present;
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

    let wayland_socket = std::env::var_os("WWN_WAYLAND_DISPLAY")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("wayland-0"));
    let wayland_pool = std::env::var_os("WWN_WAYLAND_SHM")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("wayland.shm"));

    let (tx, rx) = std::sync::mpsc::channel::<frame::HostEvent>();
    let input = input::queue();
    let _bridge = bridge::BridgeHost::spawn(control.clone(), pool.clone(), pool_size, tx.clone())?;
    wayland::spawn(wayland_socket, wayland_pool, tx, input.clone());
    // Give the listener a moment before the demo guest dials.
    std::thread::sleep(std::time::Duration::from_millis(50));
    if demo {
        demo::spawn(&control, &pool, pool_size);
    } else {
        eprintln!(
            "[wawona-windows-host] waiting for guest commits on {}",
            control.display()
        );
    }

    let mut desktop = desktop::Desktop::new(&present, probe, capture, input);
    desktop.run(rx).map_err(|err| err.to_string())
}

#[cfg(windows)]
fn runtime_dir() -> std::path::PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return std::path::PathBuf::from(local).join("Wawona");
    }
    std::env::temp_dir().join("Wawona")
}
