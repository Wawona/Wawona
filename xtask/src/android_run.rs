//! `cargo xtask run android|wearos`: build Exact APK, boot an AVD if needed, install, launch.

use crate::backend;
use crate::exact_host;
use crate::util::{cmd, detached, output, root, run as run_cmd, try_output, wait_for};
use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use std::process::Stdio;

const WEAR_AVD_PREFER: &[&str] = &["exact_wear", "WawonaWearEmulator"];

/// Phone or Wear: Exact APK → adb install → launch.
pub fn run(target: &str, do_build: bool) -> Result<()> {
    let wear = target == "wearos";
    eprintln!(
        "cargo xtask run {target}: Exact APK{}...",
        if wear { " (--wear)" } else { "" }
    );
    if !matches!(target, "android" | "wearos") {
        bail!("android_run: android|wearos (got {target})");
    }

    let apk = resolve_apk(wear, do_build)?;
    let pkg = exact_android_package()?;

    let serial = ensure_device(wear)?;
    std::env::set_var("ANDROID_SERIAL", &serial);
    eprintln!("adb serial {serial}");

    run_cmd(
        cmd("adb")
            .args(["-s", &serial, "install", "-r"])
            .arg(&apk),
    )?;
    // Resolve the installed package's actual launcher; Exact 3 uses its own
    // activity rather than the removed product Gradle MainActivity.
    let resolved = output(cmd("adb").args([
        "-s", &serial, "shell", "cmd", "package", "resolve-activity", "--brief",
        "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER", &pkg,
    ]))?;
    let prefix = format!("{pkg}/");
    let activity = resolved.lines().find(|line| line.starts_with(&prefix))
        .context("installed APK has no launcher activity")?.trim();
    let _ = try_output(cmd("adb").args(["-s", &serial, "shell", "am", "force-stop", &pkg]));
    run_cmd(cmd("adb").args([
        "-s",
        &serial,
        "shell",
        "am",
        "start",
        "-W",
        "-n",
        activity,
    ]))?;

    let alive = wait_for(45, 1000, || {
        try_output(cmd("adb").args(["-s", &serial, "shell", "pidof", &pkg]))
            .is_some_and(|s| s.chars().any(|c| c.is_ascii_digit()))
    });
    if !alive {
        let err = try_output(cmd("adb").args(["-s", &serial, "logcat", "-d", "-t", "60", "*:E"]))
            .unwrap_or_default();
        eprintln!("{err}");
        bail!("{pkg} not running after am start on {serial}");
    }

    println!("{}", apk.display());
    eprintln!("launched {pkg} on {serial}");
    Ok(())
}

fn resolve_apk(wear: bool, do_build: bool) -> Result<PathBuf> {
    if let Ok(p) = std::env::var("WAWONA_ANDROID_APK") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Ok(p);
        }
        bail!("WAWONA_ANDROID_APK missing: {}", p.display());
    }
    let tip = root().join(".build/exact").join(if wear { "wearos" } else { "android" });
    let tip_apk = tip.join("Wawona.apk");
    if do_build || !tip_apk.is_file() {
        let built = exact_host::build_android(false, wear)?;
        std::fs::create_dir_all(&tip)?;
        std::fs::copy(&built, &tip_apk)
            .with_context(|| format!("copy {} → {}", built.display(), tip_apk.display()))?;
        return Ok(tip_apk);
    }
    Ok(tip_apk)
}

fn exact_android_package() -> Result<String> {
    if let Ok(p) = std::env::var("WAWONA_ANDROID_PACKAGE") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    let exact = exact_host::exact_root()?;
    let manifest = if exact.join("android/hybrid/build.sh").is_file() {
        root().join("apps/wawona-exact3/app.json")
    } else {
        exact.join("apps/wawona/app.json")
    };
    let raw = std::fs::read_to_string(&manifest)
        .with_context(|| format!("read {}", manifest.display()))?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let id = v
        .pointer("/android/id")
        .or_else(|| v.get("id"))
        .and_then(|x| x.as_str())
        .context("app.json missing id")?;
    // Exact Gradle: applicationId = id with '-' → '_'.
    Ok(id.replace('-', "_"))
}

fn ensure_device(wear: bool) -> Result<String> {
    if let Some(s) = find_ready_serial(wear) {
        return Ok(s);
    }
    let avd = pick_avd(wear)?;
    let sdk = backend::android_sdk()?;
    let emu = sdk.join("emulator/emulator");
    if !emu.is_file() {
        bail!("no {} (Android SDK emulator)", emu.display());
    }
    let log = root().join(".build/exact").join(if wear { "wearos" } else { "android" }).join("emulator.log");
    if let Some(d) = log.parent() {
        std::fs::create_dir_all(d)?;
    }
    let _ = std::fs::remove_file(&log);
    // Detached: do not pipe qemu (SIGPIPE kills Wear boots). Softgpu + memory
    // match phone lab notes; Wear cold boot is flaky under host GPU pressure.
    let mut c = cmd(&emu);
    c.args([
        "-avd",
        &avd,
        "-no-snapshot",
        "-gpu",
        "swiftshader_indirect",
        "-memory",
        if wear { "1536" } else { "2048" },
        "-no-boot-anim",
    ])
    .stdin(Stdio::null());
    let pid = detached(c, &log)?;
    eprintln!("booting AVD {avd} (pid {pid}); log {}", log.display());

    if !wait_for(30, 1000, || find_any_emulator_serial().is_some()) {
        bail!(
            "AVD {avd} never appeared on adb (pid {pid}). See {}",
            log.display()
        );
    }
    let serial = wait_for_boot(wear, 300)?;
    Ok(serial)
}

fn wait_for_boot(wear: bool, secs: u64) -> Result<String> {
    let mut last = String::new();
    let ok = wait_for(secs, 2000, || {
        if let Some(s) = find_ready_serial(wear) {
            last = s;
            return true;
        }
        false
    });
    if ok {
        return Ok(last);
    }
    let listed = try_output(cmd("adb").arg("devices")).unwrap_or_default();
    bail!(
        "Wear/Android AVD did not finish boot (sys.boot_completed). adb:\n{listed}\n\
         Tip: open Device Manager, cold-boot exact_wear / WawonaWearEmulator, then \
         `ANDROID_SERIAL=… cargo xtask run wearos --no-rebuild`. \
         Unset a stale ANDROID_SERIAL."
    )
}

fn find_ready_serial(wear: bool) -> Option<String> {
    if let Ok(s) = std::env::var("WAWONA_ANDROID_SERIAL").or_else(|_| std::env::var("ANDROID_SERIAL"))
    {
        if !s.is_empty() && device_ready(&s) && (!wear || is_watch(&s)) {
            return Some(s);
        }
    }
    let raw = try_output(cmd("adb").arg("devices"))?;
    for line in raw.lines().skip(1) {
        let mut parts = line.split_whitespace();
        let serial = parts.next()?;
        if parts.next() != Some("device") {
            continue;
        }
        if !device_ready(serial) {
            continue;
        }
        if wear {
            if is_watch(serial) {
                return Some(serial.into());
            }
            continue;
        }
        // Phone run: prefer non-watch.
        if !is_watch(serial) {
            return Some(serial.into());
        }
    }
    None
}

fn find_any_emulator_serial() -> Option<String> {
    let raw = try_output(cmd("adb").arg("devices"))?;
    raw.lines().skip(1).find_map(|line| {
        let mut p = line.split_whitespace();
        let s = p.next()?;
        let st = p.next()?;
        (s.starts_with("emulator-") && (st == "device" || st == "offline")).then(|| s.to_string())
    })
}

fn device_ready(serial: &str) -> bool {
    try_output(cmd("adb").args(["-s", serial, "shell", "getprop", "sys.boot_completed"]))
        .is_some_and(|s| s.trim() == "1")
}

fn is_watch(serial: &str) -> bool {
    let chars = try_output(cmd("adb").args(["-s", serial, "shell", "getprop", "ro.build.characteristics"]))
        .unwrap_or_default()
        .to_ascii_lowercase();
    chars.contains("watch")
}

fn pick_avd(wear: bool) -> Result<String> {
    let key = if wear {
        "WAWONA_WEAR_AVD"
    } else {
        "WAWONA_ANDROID_AVD"
    };
    if let Ok(n) = std::env::var(key).or_else(|_| {
        if wear {
            std::env::var("EXACT_WEAR_AVD")
        } else {
            Err(std::env::VarError::NotPresent)
        }
    }) {
        if !n.is_empty() {
            return Ok(n);
        }
    }
    let sdk = backend::android_sdk()?;
    let emu = sdk.join("emulator/emulator");
    let list = output(cmd(&emu).arg("-list-avds")).unwrap_or_default();
    let avds: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
    if avds.is_empty() {
        bail!("no AVDs (`emulator -list-avds`). Create Wear: exact_wear or WawonaWearEmulator");
    }
    if wear {
        for prefer in WEAR_AVD_PREFER {
            if avds.iter().any(|a| a == prefer) {
                return Ok((*prefer).into());
            }
        }
        if let Some(a) = avds.iter().find(|a| {
            let l = a.to_ascii_lowercase();
            l.contains("wear") || l.contains("watch")
        }) {
            return Ok((*a).into());
        }
        bail!(
            "no Wear AVD among {:?}. Set WAWONA_WEAR_AVD=… or create exact_wear",
            avds
        );
    }
    // Phone: Medium_Phone or WawonaEmulator*, skip wear names.
    for prefer in ["Medium_Phone_API_36.1", "WawonaEmulator_API36", "WawonaEmulator_android_36"] {
        if avds.contains(&prefer) {
            return Ok(prefer.into());
        }
    }
    avds.iter()
        .find(|a| {
            let l = a.to_ascii_lowercase();
            !l.contains("wear") && !l.contains("tv") && !l.contains("watch")
        })
        .map(|a| (*a).to_string())
        .with_context(|| format!("no phone AVD in {avds:?}"))
}
