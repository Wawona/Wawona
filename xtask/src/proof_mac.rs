//! Mac rootless / freshness proof (virland-style, fail closed).

use crate::util::{cmd, env_or, root, run, socket_accepts, wait_for, wawona_runtime};
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use image::RgbaImage;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use wawona_bridge::{
    BufferKind, ControlMessage, SharedPool, DEFAULT_POOL_BYTES, PROTOCOL_VERSION,
};

#[derive(Parser, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Functional + freshness proof for the Mac bridge pool path.
    MacRootless {
        #[arg(long, default_value = "90")]
        frames: u64,
        #[arg(long, default_value = "60")]
        fps: u32,
    },
    /// Tip `--compositor-host` with in-app bridge listener (no `wawona-bridge-host`).
    MacRootlessProduct {
        #[arg(long, default_value = "45")]
        frames: u64,
        #[arg(long, default_value = "60")]
        fps: u32,
        #[arg(long)]
        skip_tip_build: bool,
    },
}

pub fn run_cmd(args: Args) -> Result<()> {
    match args.cmd {
        Cmd::MacRootless { frames, fps } => mac_rootless(frames, fps),
        Cmd::MacRootlessProduct {
            frames,
            fps,
            skip_tip_build,
        } => mac_rootless_product(frames, fps, skip_tip_build),
    }
}

fn artifacts_dir(root: &Path) -> PathBuf {
    root.join(".agent-device/test-artifacts/mac-proof")
}

fn mac_rootless(frames: u64, fps: u32) -> Result<()> {
    let root = root();
    let out = artifacts_dir(&root);
    fs::create_dir_all(&out)?;

    let sock = PathBuf::from("/tmp/wawona-bridge.sock");
    let pool = PathBuf::from("/tmp/wawona-bridge.pool");
    let _ = fs::remove_file(&sock);
    let _ = fs::remove_file("/tmp/wawona-freshness.done");

    run(cmd("cargo").current_dir(&root).args([
        "test",
        "--manifest-path",
        "crates/wawona-bridge/Cargo.toml",
        "--",
        "--nocapture",
    ]))?;

    run(cmd("cargo").current_dir(&root).args([
        "build",
        "--manifest-path",
        "crates/wawona-guest-agent/Cargo.toml",
        "--release",
    ]))?;

    let last_seq = Arc::new(AtomicU64::new(u64::MAX));
    let ok = Arc::new(AtomicBool::new(true));
    let seen = Arc::new(AtomicU64::new(0));
    let listener = UnixListener::bind(&sock).context("bind control sock")?;

    let last_seq_h = last_seq.clone();
    let ok_h = ok.clone();
    let seen_h = seen.clone();
    let pool_path = pool.clone();
    let server = thread::spawn(move || -> Result<()> {
        let (stream, _) = listener.accept()?;
        serve_host(stream, &pool_path, last_seq_h, ok_h, seen_h)
    });

    let agent_bin = find_agent_bin(&root)?;
    let mut child = Command::new(&agent_bin)
        .args([
            "freshness",
            "--control",
            sock.to_str().unwrap(),
            "--pool",
            pool.to_str().unwrap(),
            "--frames",
            &frames.to_string(),
            "--fps",
            &fps.to_string(),
        ])
        .current_dir(&root)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("spawn guest-agent")?;

    let started = Instant::now();
    let timeout = Duration::from_secs(30 + frames / u64::from(fps.max(1)));
    while started.elapsed() < timeout {
        if Path::new("/tmp/wawona-freshness.done").exists() {
            break;
        }
        if let Some(status) = child.try_wait()? {
            if !status.success() {
                let err = child.wait_with_output()?;
                bail!(
                    "guest-agent exited early: {}",
                    String::from_utf8_lossy(&err.stderr)
                );
            }
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = UnixStream::connect(&sock);

    server.join().expect("server thread")?;

    if !ok.load(Ordering::SeqCst) {
        bail!("freshness sequence regression detected");
    }
    let got = seen.load(Ordering::SeqCst);
    if got < frames.saturating_sub(2) {
        bail!("saw only {got} commits, want ~{frames}");
    }

    fs::write(
        out.join("mac-rootless.md"),
        format!(
            "# mac-rootless proof\n\nframes_seen={got}\nlast_seq={}\nok=true\n",
            last_seq.load(Ordering::SeqCst)
        ),
    )?;
    fs::write(
        out.join("mac-rootless.json"),
        format!(
            "{{\"frames_seen\":{got},\"ok\":true,\"fps\":{fps},\"requested_frames\":{frames}}}\n"
        ),
    )?;
    println!("proof mac-rootless OK → {}", out.display());
    Ok(())
}

fn half_build_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| (n.get() / 2).max(1))
        .unwrap_or(1)
}

/// Compositor-host for product proof. With `--skip-tip-build`, reuse a recent
/// `target/.../wawona-macos-compositor-host` so long agent shells do not SIGTERM
/// a full slice rebuild mid-proof.
fn tip_bundled_compositor_host(app: &Path) -> Option<PathBuf> {
    let p = app.join("Contents/MacOS/WawonaCompositorHost");
    p.is_file().then_some(p)
}

fn resolve_macos_compositor_host(
    root: &Path,
    skip_rebuild: bool,
    app: Option<&Path>,
) -> Result<PathBuf> {
    if let Some(app) = app {
        if let Some(p) = tip_bundled_compositor_host(app) {
            eprintln!(
                "proof: using tip-bundled compositor host at {}",
                p.display()
            );
            return Ok(p);
        }
    }
    if let Ok(raw) = std::env::var("WAWONA_MACOS_COMPOSITOR_HOST") {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Ok(p);
        }
        bail!(
            "WAWONA_MACOS_COMPOSITOR_HOST is not a file: {}",
            p.display()
        );
    }
    let cached = root
        .join("target/aarch64-apple-darwin/debug/wawona-macos-compositor-host");
    if skip_rebuild && cached.is_file() {
        eprintln!(
            "proof: reusing compositor-host at {} (skip tip/host rebuild)",
            cached.display()
        );
        return Ok(cached);
    }
    crate::backend::build_macos_compositor_host(root)
}

fn mac_rootless_product(frames: u64, fps: u32, skip_tip_build: bool) -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("mac-rootless-product requires macOS");
    }
    let root = root();
    let out = artifacts_dir(&root);
    fs::create_dir_all(&out)?;

    if !skip_tip_build {
        let jobs = half_build_jobs();
        eprintln!("tip: building macOS product (jobs={jobs})");
        run(
            cmd("cargo")
                .current_dir(&root)
                .env("CARGO_BUILD_JOBS", jobs.to_string())
                .args(["xtask", "tip", "macos", "--no-launch"]),
        )?;
    }

    let app = std::env::var("WAWONA_APP_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp/wawona-macos-tip/Wawona.app"));
    let bin = app.join("Contents/MacOS/Wawona");
    if !bin.is_file() {
        bail!(
            "tip app missing at {}; run `cargo xtask tip macos` first",
            app.display()
        );
    }

    run(cmd("cargo").current_dir(&root).args([
        "build",
        "--manifest-path",
        "crates/wawona-guest-agent/Cargo.toml",
        "--release",
    ]))?;
    let host_bin = resolve_macos_compositor_host(&root, skip_tip_build, Some(&app))?;
    let agent_bin = find_agent_bin(&root)?;

    let runtime = wawona_runtime();
    clear_product_runtime_stale(&runtime);
    let socket = env_or("WAYLAND_DISPLAY", "wayland-0");
    let bridge_sock = PathBuf::from(env_or("WWN_BRIDGE_CONTROL", "/tmp/wawona-bridge.sock"));
    let bridge_pool = PathBuf::from(env_or("WWN_BRIDGE_POOL", "/tmp/wawona-bridge.pool"));
    let _ = fs::remove_file(&bridge_sock);
    let probe_path = out.join("rootless-present.probe");
    let _ = fs::remove_file(&probe_path);
    let _ = fs::remove_file("/tmp/wawona-freshness.done");

    let host_log = out.join("rootless-product-host.log");
    let dyld = crate::backend::macosx_dyld_library_path(&root)?;
    // Tip ships `WawonaCompositorHost` + argv exec shim; proof spawns it directly.
    let mut host_cmd = cmd(&host_bin);
    host_cmd
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("WAYLAND_DISPLAY", &socket)
        .env("DYLD_LIBRARY_PATH", &dyld)
        .env("WWN_ROOTLESS_PRESENT", "1")
        .env("WWN_BRIDGE_PRESENT", "1")
        .env("WWN_BRIDGE_CONTROL", &bridge_sock)
        .env("WWN_BRIDGE_POOL", &bridge_pool)
        .env("WWN_ROOTLESS_PROBE", &probe_path);
    if let Some(xkb) = crate::backend::macosx_xkb_config_root(&root) {
        host_cmd.env("XKB_CONFIG_ROOT", xkb);
    }
    let host = host_cmd
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            fs::File::create(&host_log).context("host log")?,
        ))
        .spawn()
        .context("spawn compositor-host")?;

    struct HostGuard(std::process::Child);
    impl Drop for HostGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut host_guard = HostGuard(host);

    let sock_path = runtime.join(&socket);
    let wait_secs: u64 = env_or("WAWONA_ROOTLESS_SOCKET_WAIT", "90").parse().unwrap_or(90);
    let mut host_died = false;
    let up = wait_for(wait_secs, 500, || {
        host_died = host_guard.0.try_wait().ok().flatten().is_some();
        host_died || socket_accepts(&sock_path)
    });
    if !up || host_died {
        bail!(
            "compositor-host failed before {} (see {})",
            sock_path.display(),
            host_log.display()
        );
    }
    let mut host_ready = false;
    let start_ok = wait_for(45, 200, || {
        host_died = host_guard.0.try_wait().ok().flatten().is_some();
        if host_died {
            return true;
        }
        let tail = fs::read_to_string(&host_log).unwrap_or_default();
        if tail.contains("panicked at") {
            return true;
        }
        if tail.contains("Compositor started successfully") {
            host_ready = true;
            return true;
        }
        false
    });
    let host_tail = fs::read_to_string(&host_log).unwrap_or_default();
    if host_died || host_tail.contains("panicked at") {
        bail!(
            "compositor-host panicked during start (see {})",
            host_log.display()
        );
    }
    if !start_ok || !host_ready {
        bail!(
            "compositor-host did not finish start (see {})",
            host_log.display()
        );
    }

    // In-app listener must own the bridge sock (never `wawona-bridge-host` in parallel).
    if !wait_for(30, 200, || bridge_sock.exists()) {
        let tail: String = host_tail
            .lines()
            .rev()
            .take(20)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        bail!(
            "in-app bridge control socket missing at {} (do not start wawona-bridge-host). host log tail:\n{tail}",
            bridge_sock.display()
        );
    }

    let wayland_client = find_wayland_shm_client(&app, &bin);
    let mut wayland_note = String::from("skipped (no weston-simple-shm on tip or PATH)");
    if let Some(client) = &wayland_client {
        let wlog = out.join("weston-simple-shm.log");
        let mut child = cmd(client)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", &socket)
            .stdout(Stdio::null())
            .stderr(Stdio::from(fs::File::create(&wlog)?))
            .spawn()
            .context("spawn weston-simple-shm")?;
        std::thread::sleep(Duration::from_secs(2));
        if child.try_wait()?.is_some() {
            wayland_note = format!("weston-simple-shm exited early (see {})", wlog.display());
        } else {
            wayland_note = format!("running {}", client.display());
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    let mut guest = cmd(&agent_bin)
        .args([
            "freshness",
            "--control",
            bridge_sock.to_str().unwrap(),
            "--pool",
            bridge_pool.to_str().unwrap(),
            "--frames",
            &frames.to_string(),
            "--fps",
            &fps.to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("spawn guest-agent freshness")?;

    let started = Instant::now();
    let timeout = Duration::from_secs(45 + frames / u64::from(fps.max(1)));
    let want_seq = frames.saturating_sub(2);
    let mut last_seq = 0_u64;
    while started.elapsed() < timeout {
        if let Some(seq) = read_probe_seq(&probe_path) {
            last_seq = seq;
            if seq >= want_seq {
                break;
            }
        }
        if Path::new("/tmp/wawona-freshness.done").exists() {
            if let Some(seq) = read_probe_seq(&probe_path) {
                last_seq = seq;
            }
            break;
        }
        if let Some(status) = guest.try_wait()? {
            if !status.success() {
                let err = guest.wait_with_output()?;
                bail!(
                    "guest-agent exited {:?}: {}",
                    status.code(),
                    String::from_utf8_lossy(&err.stderr)
                );
            }
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = guest.kill();
    let _ = guest.wait();

    let shot = out.join("rootless-product-desktop.png");
    let _ = cmd("screencapture").args(["-x", shot.to_str().unwrap()]).status();
    let png_ok = shot
        .is_file()
        .then(|| png_has_content(&shot))
        .transpose()?
        .unwrap_or(false);

    if last_seq < want_seq {
        let tail = fs::read_to_string(&host_log).unwrap_or_default();
        let tail: String = tail.lines().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        bail!(
            "rootless Metal present not proved: max frame_seq={last_seq}, want>={want_seq}. host log tail:\n{tail}"
        );
    }
    if !png_ok {
        eprintln!(
            "warn: desktop PNG missing or low variance ({}) — frame_seq still required pass",
            shot.display()
        );
    }

    fs::write(
        out.join("mac-rootless-product.md"),
        format!(
            "# mac-rootless product proof\n\n\
             bridge_sock={}\n\
             wayland_socket={}\n\
             last_presented_frame_seq={last_seq}\n\
             png_non_blank={png_ok}\n\
             wayland_client={wayland_note}\n\
             \n\
             Host binary: `wawona-macos-compositor-host` (until Exact tip honors \
             `--compositor-host`). Sock rule: only that compositor binds `{}`. \
             Do not run `wawona-bridge-host` beside the in-app listener \
             (`WWN_BRIDGE_PRESENT` defaults on).\n",
            bridge_sock.display(),
            sock_path.display(),
            bridge_sock.display()
        ),
    )?;
    fs::write(
        out.join("mac-rootless-product.json"),
        format!(
            "{{\"last_presented_frame_seq\":{last_seq},\"png_non_blank\":{png_ok},\"frames_requested\":{frames}}}\n"
        ),
    )?;
    eprintln!("proof mac-rootless-product OK → {}", out.display());
    Ok(())
}

fn clear_product_runtime_stale(runtime: &Path) {
    let _ = fs::create_dir_all(runtime);
    let _ = fs::set_permissions(runtime, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    for stale in [
        "wayland-0",
        "wayland-0.lock",
        "compositor-host.lock",
        "instance.lock",
    ] {
        let _ = fs::remove_file(runtime.join(stale));
    }
}

fn find_wayland_shm_client(app: &Path, bin: &Path) -> Option<PathBuf> {
    let res = app.join("Contents/Resources");
    [res.join("bin/weston-simple-shm"), res.join("libexec/weston-simple-shm"), bin.with_file_name("weston-simple-shm")]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| {
            std::env::var_os("PATH").and_then(|paths| {
                std::env::split_paths(&paths)
                    .map(|d| d.join("weston-simple-shm"))
                    .find(|p| p.is_file())
            })
        })
}

fn read_probe_seq(path: &Path) -> Option<u64> {
    let text = fs::read_to_string(path).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("max_seq=") {
            return rest.trim().parse().ok();
        }
        if let Some(rest) = line.strip_prefix("frame_seq=") {
            if let Ok(v) = rest.trim().parse() {
                return Some(v);
            }
        }
    }
    None
}

fn png_has_content(path: &Path) -> Result<bool> {
    let img = image::open(path).context("open screenshot")?.to_rgba8();
    Ok(!pixels_are_blank(&img))
}

fn pixels_are_blank(img: &RgbaImage) -> bool {
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 {
        return true;
    }
    let mut distinct = std::collections::HashSet::new();
    let step_x = (w / 16).max(1);
    let step_y = (h / 16).max(1);
    for y in (0..h).step_by(step_y as usize) {
        for x in (0..w).step_by(step_x as usize) {
            let p = img.get_pixel(x, y);
            if p[3] < 8 {
                continue;
            }
            let key = (p[0] / 8, p[1] / 8, p[2] / 8);
            distinct.insert(key);
            if distinct.len() >= 12 {
                return false;
            }
        }
    }
    distinct.len() < 4
}

fn find_agent_bin(root: &Path) -> Result<PathBuf> {
    let candidates = [
        root.join("crates/wawona-guest-agent/target/release/wawona-guest-agent"),
        root.join("target/release/wawona-guest-agent"),
    ];
    for c in candidates {
        if c.exists() {
            return Ok(c);
        }
    }
    bail!("could not locate wawona-guest-agent binary after build")
}

fn serve_host(
    stream: UnixStream,
    pool_path: &Path,
    last_seq: Arc<AtomicU64>,
    ok: Arc<AtomicBool>,
    seen: Arc<AtomicU64>,
) -> Result<()> {
    let mut pool = SharedPool::create_or_open(pool_path, DEFAULT_POOL_BYTES)?;
    let reader = BufReader::new(&stream);
    for line in reader.lines() {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let msg = ControlMessage::decode_line(line.as_bytes())?;
        match msg {
            ControlMessage::Hello { version } => {
                if version != PROTOCOL_VERSION {
                    bail!("bad hello version {version}");
                }
            }
            ControlMessage::SurfaceCommit(c) => {
                let prev = last_seq.load(Ordering::SeqCst);
                if prev != u64::MAX && c.frame_seq <= prev {
                    ok.store(false, Ordering::SeqCst);
                }
                last_seq.store(c.frame_seq, Ordering::SeqCst);
                seen.fetch_add(1, Ordering::SeqCst);
                if matches!(c.kind, BufferKind::ShmArgb8888) {
                    let px = pool.read_argb_pixel(c.pool_offset, c.stride)?;
                    let encoded = u32::from_le_bytes(px) as u64;
                    if c.frame_seq <= u32::MAX as u64 && encoded != c.frame_seq {
                        ok.store(false, Ordering::SeqCst);
                    }
                }
            }
            ControlMessage::Goodbye => break,
            ControlMessage::Ping => {}
        }
    }
    Ok(())
}
