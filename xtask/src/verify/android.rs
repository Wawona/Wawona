use super::{Check, Opts};
use crate::exact_host;
use anyhow::{Context, Result};
use regex::Regex;

const JNI: &str = "src/platform/android/android_jni.c";

/// toolchain.toml pins the Android SDK and NDK; Exact's Android host must
/// compile against the same ones.
pub fn config(c: &mut Check, _: &Opts) -> Result<String> {
    let pins = crate::toolchain::load()?.android;
    let gradle_path = match exact_host::exact_root() {
        Ok(exact) => exact.join("host/android/app/build.gradle.kts"),
        Err(_) => return Ok("toolchain.toml (Exact Android Gradle absent; skip pin check)".into()),
    };
    let Ok(gradle) = std::fs::read_to_string(&gradle_path) else {
        return Ok("toolchain.toml (Exact Android Gradle absent; skip pin check)".into());
    };
    let rel = gradle_path.display().to_string();
    let value = |key: &str, quoted: bool| -> Result<String> {
        let pat = if quoted { format!(r#"{key}\s*=\s*"([^"]+)""#) } else { format!(r"{key}\s*=\s*([0-9]+)") };
        Regex::new(&pat)?.captures(&gradle).map(|m| m[1].to_string()).with_context(|| format!("{rel}: missing {key}"))
    };
    let compile = value("compileSdk", false).ok().or_else(|| {
        Regex::new(r"compileSdk\s*\{[^}]*release\((\d+)\)").ok()?.captures(&gradle).map(|m| m[1].to_string())
    });
    if let Some(have) = compile {
        if have != pins.compile_sdk.to_string() {
            c.fail(format!("compileSdk mismatch: toolchain.toml={}, gradle={have}", pins.compile_sdk));
        }
    }
    for (key, want, quoted) in [
        ("targetSdk", pins.target_sdk.to_string(), false),
        ("buildToolsVersion", pins.build_tools.clone(), true),
        ("ndkVersion", pins.ndk.clone(), true),
    ] {
        let have = value(key, quoted)?;
        if have != want {
            c.fail(format!("{key} mismatch: toolchain.toml={want:?}, gradle={have:?}"));
        }
    }
    Ok("toolchain.toml".into())
}

/// Legacy keep-set: the JNI shell resolves and installs the bundled tools.
pub fn shell_tools(c: &mut Check, _: &Opts) -> Result<String> {
    c.need(
        JNI,
        &["libzsh_bin.so", "libwaypipe_bin.so", "StrictHostKeyChecking=accept-new"],
        "the JNI shell resolves and installs the keep-set tools and uses OpenSSH argv",
    );
    Ok("OpenSSH portable argv in JNI".into())
}

/// The checklist and the signatures `cargo xtask ci baseline` classifies.
pub fn upgrade_guardrails(c: &mut Check, _: &Opts) -> Result<String> {
    c.need(
        "docs/android-upgrade-guardrails.md",
        &[
            "## Scope Triggers",
            "## Pre-upgrade Checklist",
            "## Platform Smoke Validation",
            "## Blocker Signatures",
            "## Acceptance Criteria",
            "`linux-x86_64`",
            "`linux-arm64`",
            "`darwin-arm64`",
            "`darwin-x86_64`",
        ],
        "upgrade checklist section",
    );
    let have: Vec<&str> = crate::ci::SIGNATURES.iter().map(|s| s.0).collect();
    for key in ["toolchain_path_missing", "neon_builtin_mismatch", "gradle_daemon", "gradle_oom"] {
        if !have.contains(&key) {
            c.fail(format!("ci baseline is missing blocker signature {key}"));
        }
    }
    Ok("checklist and signatures".into())
}

