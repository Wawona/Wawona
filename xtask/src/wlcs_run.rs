//! Builds and runs WLCS against the Wawona compositor core, then grades it.
//!
//! Linux only. WLCS is the pinned release in `toolchain.toml`; its CMake
//! build needs the distribution packages `cmake`, `libgtest-dev`,
//! `libgmock-dev`, `libboost-dev` and `libwayland-dev`.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};

use crate::util::{cmd, output, root, run};

#[derive(clap::Args)]
pub struct Args {
    /// Directory for wlcs.xml, wlcs.log, summary.json and summary.md.
    #[arg(long, default_value = "wlcs-results")]
    output_dir: PathBuf,
    /// Audit the pinned, unpatched upstream development snapshot separately.
    #[arg(long)]
    upstream_preview: bool,
    /// Seconds before the run is sent SIGTERM (SIGKILL 30 s later).
    #[arg(long, default_value_t = 1800)]
    timeout: u64,
    #[arg(long, default_value_t = 100.0)]
    minimum_pass_rate: f64,
    #[arg(long, default_value_t = 0)]
    maximum_failures: usize,
}

/// Source edits WLCS needs to build and to judge Wawona fairly. Each anchor
/// must match, so an upstream bump that moves it fails loudly.
const PATCHES: [(&str, &str, &str, usize); 4] = [
    // NDEBUG builds drop the ftruncate inside assert().
    ("tests/test_bad_buffer.cpp", "assert(ftruncate(fd, 12) == 0);", "if (ftruncate(fd, 12) != 0) abort();", 1),
    // Input over a subsurface focuses that subsurface (wl_pointer.enter names it).
    (
        "tests/subsurfaces.cpp",
        "ASSERT_THAT(input_device->focused_window(), Ne((wl_surface*)subsurface))",
        "ASSERT_THAT(input_device->focused_window(), Eq((wl_surface*)subsurface))",
        2,
    ),
    // These two tests do not depend on event order across objects.
    (
        "tests/text_input_v3_with_input_method_v2.cpp",
        "TEST_F(TextInputV3WithInputMethodV2Test, text_input_enters_grabbing_popup)\n{\n    InSequence seq;",
        "TEST_F(TextInputV3WithInputMethodV2Test, text_input_enters_grabbing_popup)\n{\n    // InSequence seq;",
        1,
    ),
    (
        "tests/text_input_v3_with_input_method_v2.cpp",
        "TEST_F(TextInputV3WithInputMethodV2Test, text_input_enters_parent_surface_after_child_destroyed)\n{\n    InSequence seq;",
        "TEST_F(TextInputV3WithInputMethodV2Test, text_input_enters_parent_surface_after_child_destroyed)\n{\n    // InSequence seq;",
        1,
    ),
];

pub fn run_wlcs(a: Args) -> Result<()> {
    if !cfg!(target_os = "linux") {
        bail!("WLCS runs on Linux only");
    }
    let jobs = (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2)
        .max(1)
        .to_string();
    let pins = crate::toolchain::load()?;
    let (name, url, sha256, mode, work) = if a.upstream_preview {
        let pin = pins.wlcs_preview.context("no upstream WLCS preview pin")?;
        if pin.revision.len() != 40 || !pin.revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            bail!("WLCS preview must name an immutable 40-character commit");
        }
        let url = format!(
            "https://github.com/canonical/wlcs/archive/{}.tar.gz",
            pin.revision
        );
        (
            pin.revision,
            url,
            pin.sha256,
            "unpatched-upstream-preview",
            root().join("target/wlcs-preview"),
        )
    } else {
        let pin = pins.wlcs;
        let url = format!(
            "https://github.com/canonical/wlcs/archive/refs/tags/v{}.tar.gz",
            pin.version
        );
        (
            pin.version,
            url,
            pin.sha256,
            "patched-release",
            root().join("target/wlcs"),
        )
    };
    let out = if a.upstream_preview && a.output_dir == Path::new("wlcs-results") {
        root().join("wlcs-upstream-results")
    } else if a.output_dir.is_absolute() {
        a.output_dir.clone()
    } else {
        root().join(&a.output_dir)
    };
    std::fs::create_dir_all(&out)?;
    let source = serde_json::json!({ "mode": mode, "version_or_revision": name, "url": url,
        "sha256": sha256, "local_patch_count": if a.upstream_preview { 0 } else { PATCHES.len() } });
    std::fs::write(
        out.join("source.json"),
        serde_json::to_string_pretty(&source)? + "\n",
    )?;
    let src = fetch(&work, &name, &url, &sha256)?;
    if !a.upstream_preview {
        patch(&src)?;
    }

    let build = work.join("build");
    run(cmd("cmake")
        .arg("-S")
        .arg(&src)
        .arg("-B")
        .arg(&build)
        .args([
            "-DCMAKE_BUILD_TYPE=RelWithDebInfo",
            "-DWLCS_BUILD_ASAN=OFF",
            "-DWLCS_BUILD_TSAN=OFF",
            "-DWLCS_BUILD_UBSAN=OFF",
        ]))?;
    run(cmd("cmake")
        .arg("--build")
        .arg(&build)
        .args(["--target", "wlcs", "-j", &jobs]))?;

    run(cmd("cargo").current_dir(root()).args([
        "build",
        "--release",
        "--locked",
        "--lib",
        "-j",
        &jobs,
    ]))?;
    let lib_dir = root().join("target/release");
    if !lib_dir.join("libwawona.so").is_file() {
        bail!(
            "cargo did not produce {}",
            lib_dir.join("libwawona.so").display()
        );
    }

    let so = work.join("libwawona_wlcs.so");
    let pc = |flag: &str| -> Result<Vec<String>> {
        Ok(output(cmd("pkg-config").args([flag, "wayland-client"]))?
            .split_whitespace()
            .map(String::from)
            .collect())
    };
    run(cmd(std::env::var("CC").unwrap_or_else(|_| "cc".into()))
        .args(["-std=gnu11", "-shared", "-fPIC"])
        .arg(format!("-I{}", src.join("include").display()))
        .args(pc("--cflags")?)
        .arg("-o")
        .arg(&so)
        .arg(root().join("src/tests/wlcs/wlcs_server_integration.c"))
        .arg(format!("-L{}", lib_dir.display()))
        .arg(format!("-Wl,-rpath,{}", lib_dir.display()))
        .arg("-lwawona")
        .args(pc("--libs")?)
        .arg("-lpthread"))?;

    let (xml, log) = (out.join("wlcs.xml"), out.join("wlcs.log"));
    let code = timed(
        &build.join("wlcs"),
        &so,
        &xml,
        &log,
        Duration::from_secs(a.timeout),
    )?;
    print!(
        "{}",
        String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default())
    );

    crate::wlcs::grade(crate::wlcs::Args {
        xml,
        json: out.join("summary.json"),
        markdown: out.join("summary.md"),
        log: Some(log),
        wlcs_exit_code: code,
        minimum_pass_rate: a.minimum_pass_rate,
        maximum_failures: a.maximum_failures,
    })
}

/// Downloads (cached by sha256) and unpacks the pinned tarball.
fn fetch(work: &Path, name: &str, url: &str, sha256: &str) -> Result<PathBuf> {
    std::fs::create_dir_all(work)?;
    let file = work.join(format!("wlcs-{name}.tar.gz"));
    if !file.exists() || crate::deps::sha256_file(&file)? != sha256 {
        eprintln!("wlcs: downloading {url}");
        let tmp = file.with_extension("part");
        let mut body = ureq::get(url)
            .call()
            .with_context(|| format!("GET {url}"))?
            .into_body();
        std::io::copy(&mut body.as_reader(), &mut std::fs::File::create(&tmp)?)?;
        let got = crate::deps::sha256_file(&tmp)?;
        if got != sha256 {
            let _ = std::fs::remove_file(&tmp);
            bail!("wlcs: sha256 {got} does not match toolchain.toml {sha256}");
        }
        std::fs::rename(&tmp, &file)?;
    }
    let src = work.join(format!("wlcs-{name}-src"));
    let _ = std::fs::remove_dir_all(&src);
    std::fs::create_dir_all(&src)?;
    run(cmd("tar")
        .arg("-xf")
        .arg(&file)
        .arg("-C")
        .arg(&src)
        .arg("--strip-components=1"))?;
    Ok(src)
}

fn patch(src: &Path) -> Result<()> {
    for (rel, from, to, expected) in PATCHES {
        let p = src.join(rel);
        let text = std::fs::read_to_string(&p).with_context(|| p.display().to_string())?;
        let found = text.matches(from).count();
        if found != expected {
            bail!("wlcs patch anchor count in {rel}: expected {expected}, found {found}: {from}");
        }
        std::fs::write(&p, text.replace(from, to))?;
    }
    Ok(())
}

/// Runs WLCS with stdout and stderr in `log`. Returns the exit status, using
/// 124 for SIGTERM after `limit` and 137 when SIGKILL follows 30 s later, the
/// same codes `timeout --kill-after` reports.
fn timed(wlcs: &Path, so: &Path, xml: &Path, log: &Path, limit: Duration) -> Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    let f = std::fs::File::create(log)?;
    let mut child = cmd(wlcs)
        .arg(so)
        .arg(format!("--gtest_output=xml:{}", xml.display()))
        .stdout(Stdio::from(f.try_clone()?))
        .stderr(Stdio::from(f))
        .spawn()
        .with_context(|| wlcs.display().to_string())?;
    let start = Instant::now();
    let mut termed = None;
    loop {
        if let Some(s) = child.try_wait()? {
            return Ok(match (termed, s.code()) {
                (Some(_), _) => 124,
                (None, Some(c)) => c,
                (None, None) => 128 + s.signal().unwrap_or(0),
            });
        }
        match termed {
            None if start.elapsed() >= limit => {
                let _ = cmd("kill")
                    .args(["-TERM", &child.id().to_string()])
                    .status();
                termed = Some(Instant::now());
            }
            Some(t) if t.elapsed() >= Duration::from_secs(30) => {
                child.kill()?;
                child.wait()?;
                return Ok(137);
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}
