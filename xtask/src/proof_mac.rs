//! Mac rootless / freshness proof (virland-style, fail closed).

use crate::util::{cmd, root, run};
use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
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
}

pub fn run_cmd(args: Args) -> Result<()> {
    match args.cmd {
        Cmd::MacRootless { frames, fps } => mac_rootless(frames, fps),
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
