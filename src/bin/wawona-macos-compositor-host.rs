//! Headless macOS Wayland compositor service (host-Wayland proof path).
//! Same socket + in-app bridge listener as product `Wawona --compositor-host`;
//! Exact tip UI does not ship that argv entry yet.

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use std::path::PathBuf;
    use std::time::Duration;
    use wawona::WawonaCore;

    let runtime_dir = std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(format!("/tmp/wawona-{}", unsafe { libc::getuid() })));
    std::fs::create_dir_all(&runtime_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&runtime_dir, std::fs::Permissions::from_mode(0o700))?;
    }
    std::env::set_var("XDG_RUNTIME_DIR", &runtime_dir);

    let socket = std::env::var("WAYLAND_DISPLAY").ok();
    let core = WawonaCore::new();
    core.set_force_ssd(true);
    core.set_output_size(1280, 800, 1.0);
    core.start(socket)?;

    loop {
        if !core.is_running() {
            break;
        }
        let _ = core.dispatch_events(16);
        std::thread::sleep(Duration::from_millis(8));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("wawona-macos-compositor-host: macOS only");
    std::process::exit(2);
}