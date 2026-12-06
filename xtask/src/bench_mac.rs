//! Mac present benchmarks. Writes JSON under mac-bench/.

use crate::util::{cmd, root, run};
use anyhow::Result;
use clap::{Parser, Subcommand};
use std::fs;
use std::time::Instant;

#[derive(Parser, Debug)]
pub struct Args {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand, Debug)]
pub enum Cmd {
    /// Pool write + decode microbench (proxy for shm present path).
    MacPresent {
        #[arg(long, default_value = "300")]
        frames: u32,
        #[arg(long, default_value = "1920")]
        width: u32,
        #[arg(long, default_value = "1080")]
        height: u32,
    },
}

pub fn run_cmd(args: Args) -> Result<()> {
    match args.cmd {
        Cmd::MacPresent {
            frames,
            width,
            height,
        } => mac_present(frames, width, height),
    }
}

fn mac_present(frames: u32, width: u32, height: u32) -> Result<()> {
    let root = root();
    let out = root.join(".agent-device/test-artifacts/mac-bench");
    fs::create_dir_all(&out)?;

    run(cmd("cargo").current_dir(&root).args([
        "test",
        "--manifest-path",
        "crates/wawona-bridge/Cargo.toml",
        "write_read_pixel",
        "--",
        "--nocapture",
    ]))?;

    let stride = width * 4;
    let frame_len = (stride * height) as usize;
    let mut pool = wawona_bridge::SharedPool::create_or_open(
        "/tmp/wawona-bench.pool",
        wawona_bridge::DEFAULT_POOL_BYTES,
    )?;
    let mut buf = vec![0u8; frame_len];
    let t0 = Instant::now();
    for i in 0..frames {
        buf[0..4].copy_from_slice(&(i as u32).to_le_bytes());
        pool.write_at(0, &buf)?;
        let _ = pool.read_argb_pixel(0, stride)?;
    }
    let elapsed = t0.elapsed();
    let fps = f64::from(frames) / elapsed.as_secs_f64().max(1e-9);
    let ms_per = elapsed.as_secs_f64() * 1000.0 / f64::from(frames.max(1));

    let json = format!(
        "{{\n  \"frames\": {frames},\n  \"width\": {width},\n  \"height\": {height},\n  \"elapsed_ms\": {:.3},\n  \"fps\": {:.2},\n  \"ms_per_frame\": {:.3},\n  \"path\": \"shm_pool_upload\",\n  \"virland_reference\": {{\"vk_iosurface_target_ms\": 1.9}}\n}}\n",
        elapsed.as_secs_f64() * 1000.0,
        fps,
        ms_per
    );
    fs::write(out.join("mac-present.json"), &json)?;
    fs::write(
        out.join("mac-present.md"),
        format!(
            "# mac-present bench\n\n- frames: {frames}\n- size: {width}x{height}\n- fps: {fps:.2}\n- ms/frame: {ms_per:.3}\n\nBar: beat full-buffer naive copies; VK/IOSurface target ~1.4–1.9 ms class (virland).\n"
        ),
    )?;
    println!("bench mac-present OK → {}", out.display());
    print!("{json}");
    Ok(())
}
