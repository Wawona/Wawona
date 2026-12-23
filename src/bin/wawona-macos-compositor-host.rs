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

    let mut presented_frames = 0u32;
    loop {
        if !core.is_running() {
            break;
        }
        let _ = core.dispatch_events(16);
        // Same queue the AppKit presenter polls. This host has no NSWindow.
        // Draining it is what schedules frame callbacks and releases a buffer
        // that is no longer the current one. Every wl_shm client uses this path.
        for event in core.poll_window_events() {
            match &event {
                wawona::ffi::types::WindowEvent::Created { window_id, config } => {
                    eprintln!(
                        "R6-TXN site=window-created id={} {}x{}",
                        window_id.id, config.width, config.height
                    );
                }
                wawona::ffi::types::WindowEvent::Destroyed { window_id } => {
                    eprintln!("R6-TXN site=window-destroyed id={}", window_id.id);
                }
                _ => {}
            }
        }
        while let Some(buf) = core.pop_pending_buffer() {
            presented_frames += 1;
            let (w, h) = (buf.buffer.data.width(), buf.buffer.data.height());
            eprintln!(
                "R6-TXN site=present-queue frame={} window={} surface={} buffer={} {}x{}",
                presented_frames, buf.window_id.id, buf.surface_id.id, buf.buffer.id.id, w, h
            );
            if presented_frames == 1 {
                if let Ok(dir) = std::env::var("WAWONA_SHM_CAPTURE") {
                    if let wawona::ffi::types::BufferData::Shm { pixels, stride, .. } =
                        &buf.buffer.data
                    {
                        let path = std::path::PathBuf::from(dir).join("shm-frame1.ppm");
                        if let Err(err) = write_checker_ppm(&path, pixels, w, h, *stride) {
                            eprintln!("R6-TXN site=ppm-write error={err}");
                        } else {
                            eprintln!("R6-TXN site=ppm-write path={}", path.display());
                        }
                    }
                }
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u32)
                .unwrap_or(0);
            // Pixels were copied out of SHM. That is consumer completion, not
            // a physical display present. wp_presentation stays with the AppKit path.
            core.notify_buffer_consumed(buf.surface_id, Some(buf.buffer.id), stamp);
            let mut discarded = 0u32;
            loop {
                let content = core.latest_presentation_content(buf.surface_id.id);
                if content == 0 {
                    break;
                }
                discarded += core.discard_content(
                    wawona::ffi::types::SurfaceId {
                        id: buf.surface_id.id,
                    },
                    content,
                );
            }
            eprintln!(
                "R6-TXN site=presentation-terminal surface={} buffer={} display=false discarded={discarded}",
                buf.surface_id.id, buf.buffer.id.id
            );
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    Ok(())
}

/// First SHM frame as a PPM. This is evidence of the copied pixels, not an NSWindow.
#[cfg(target_os = "macos")]
fn write_checker_ppm(
    path: &std::path::Path,
    pixels: &[u8],
    width: u32,
    height: u32,
    stride: u32,
) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    for y in 0..height as usize {
        let row = y * stride as usize;
        for x in 0..width as usize {
            let i = row + x * 4;
            if i + 2 >= pixels.len() {
                break;
            }
            // Wayland SHM is little-endian ARGB in memory as B,G,R,A on this host.
            file.write_all(&[pixels[i + 2], pixels[i + 1], pixels[i]])?;
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("wawona-macos-compositor-host: macOS only");
    std::process::exit(2);
}
