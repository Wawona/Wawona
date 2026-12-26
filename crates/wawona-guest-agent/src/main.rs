//! Guest-side helper: owns a Wayland display socket for apps and forwards
//! commits to the Wawona host over the bridge control channel.
//!
//! Phase 1: synthetic SHM commits + freshness probe client helper.
//! Later: real wayland-server proxy + remoted Vulkan ICD.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use wawona_bridge::{BufferKind, ProducerSession, SharedPool, SurfaceCommit, DEFAULT_POOL_BYTES};

#[derive(Parser, Debug)]
#[command(
    name = "wawona-guest-agent",
    about = "Wawona guest Wayland bridge agent"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Connect to host control socket and send Hello.
    /// With `--listen`, bind the control path (Apple Container `--publish-socket`).
    Serve {
        #[arg(long, default_value = "/tmp/wawona-bridge.sock")]
        control: PathBuf,
        #[arg(long, default_value = "/tmp/wawona-bridge.pool")]
        pool: PathBuf,
        /// Bind and accept (guest listens; host dials published socket).
        #[arg(long, default_value_t = false)]
        listen: bool,
    },
    /// Paint a freshness probe pattern into the shared pool and commit frames.
    Freshness {
        #[arg(long, default_value = "/tmp/wawona-bridge.sock")]
        control: PathBuf,
        #[arg(long, default_value = "/tmp/wawona-bridge.pool")]
        pool: PathBuf,
        #[arg(long, default_value_t = 64)]
        width: u32,
        #[arg(long, default_value_t = 64)]
        height: u32,
        #[arg(long, default_value_t = 120)]
        frames: u64,
        #[arg(long, default_value_t = 60)]
        fps: u32,
        /// Bind and accept (Apple Container publish-socket path).
        #[arg(long, default_value_t = false)]
        listen: bool,
        /// Completion marker, scoped to the caller's test directory.
        #[arg(long, default_value = "/tmp/wawona-freshness.done")]
        done: PathBuf,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    match Cli::parse().cmd {
        Cmd::Serve {
            control,
            pool,
            listen,
        } => serve(control, pool, listen),
        Cmd::Freshness {
            control,
            pool,
            width,
            height,
            frames,
            fps,
            listen,
            done,
        } => freshness(control, pool, width, height, frames, fps, listen, done),
    }
}

fn connect(control: &PathBuf) -> Result<UnixStream> {
    UnixStream::connect(control).with_context(|| format!("connect {}", control.display()))
}

fn open_control(control: &PathBuf, listen: bool) -> Result<UnixStream> {
    if !listen {
        return connect(control);
    }
    let _ = std::fs::remove_file(control);
    let listener =
        UnixListener::bind(control).with_context(|| format!("listen {}", control.display()))?;
    tracing::info!("guest listening {}", control.display());
    let (stream, _) = listener
        .accept()
        .with_context(|| format!("accept {}", control.display()))?;
    Ok(stream)
}

fn start_transport(
    control: &PathBuf,
    listen: bool,
    pool_size: u64,
) -> Result<ProducerSession<UnixStream>> {
    let stream = open_control(control, listen)?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    ProducerSession::connect(stream, pool_size).context("v2 bridge handshake")
}

fn serve(control: PathBuf, pool_path: PathBuf, listen: bool) -> Result<()> {
    let pool = SharedPool::create_or_open(&pool_path, DEFAULT_POOL_BYTES)?;
    let mut session = start_transport(&control, listen, pool.size())?;
    tracing::info!("guest agent hello ok; pool={}", pool_path.display());
    // Keepalive loop until host closes.
    loop {
        session.ping()?;
        thread::sleep(Duration::from_secs(5));
    }
}

fn freshness(
    control: PathBuf,
    pool_path: PathBuf,
    width: u32,
    height: u32,
    frames: u64,
    fps: u32,
    listen: bool,
    done: PathBuf,
) -> Result<()> {
    let mut pool = SharedPool::create_or_open(&pool_path, DEFAULT_POOL_BYTES)?;
    let mut session = start_transport(&control, listen, pool.size())?;

    anyhow::ensure!(
        (1..=4096).contains(&width) && (1..=4096).contains(&height),
        "invalid frame geometry"
    );
    let stride = width * 4;
    let frame_bytes = (u64::from(stride) * u64::from(height)) as usize;
    let mut buf = vec![0u8; frame_bytes];
    let period = Duration::from_nanos(1_000_000_000u64 / u64::from(fps.max(1)));

    for seq in 0..frames {
        // Fill solid color; encode frame_seq in top-left pixel as little-endian u32.
        let r = ((seq * 17) % 256) as u8;
        let g = ((seq * 29) % 256) as u8;
        let b = ((seq * 43) % 256) as u8;
        for px in buf.chunks_exact_mut(4) {
            px[0] = b;
            px[1] = g;
            px[2] = r;
            px[3] = 0xff;
        }
        let seq_bytes = (seq as u32).to_le_bytes();
        buf[0..4].copy_from_slice(&seq_bytes);

        session.submit(
            &mut pool,
            SurfaceCommit {
                surface_id: 1,
                width,
                height,
                stride,
                pool_offset: 0,
                kind: BufferKind::ShmArgb8888,
                frame_seq: seq,
            },
            &buf,
        )?;
        thread::sleep(period);
    }

    session.finish()?;
    // Touch a marker file so host proof can detect completion without socket race.
    let mut done = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(done)?;
    writeln!(done, "{frames}")?;
    Ok(())
}
