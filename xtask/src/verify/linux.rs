use super::{Check, Opts};
use anyhow::Result;
use regex::Regex;

/// `src/linux/bundled_clients.rs` stays 1:1 with Apple's kAllBundledClients:
/// same ids, names and order.
pub fn bundled_clients(c: &mut Check, _: &Opts) -> Result<String> {
    let apple = "Sources/WawonaUI/Machines/Catalog/WWNMachinesViewModel.swift";
    let linux = "src/linux/bundled_clients.rs";
    let (Some(a), Some(l)) = (c.text(apple), c.text(linux)) else { return Ok(String::new()) };
    let pairs = |re: &str, src: &str| -> Vec<(String, String)> {
        Regex::new(re).unwrap().captures_iter(src).map(|m| (m[1].to_string(), m[2].to_string())).collect()
    };
    let all = pairs(
        r#"BundledClient\(\s*id:\s*"([^"]+)"\s*,\s*name:\s*"([^"]+)""#,
        &a,
    );
    // Host-Wayland: empty keep-set (no shell / wasm / fastfetch).
    let keep: Vec<_> = all
        .into_iter()
        .filter(|(id, _)| id == "wawona-shell" || id == "wawona-wasm" || id == "fastfetch")
        .collect();
    if !keep.is_empty() {
        c.fail(format!(
            "expected empty product keep-set in kAllBundledClients, found {:?}",
            keep.iter().map(|p| &p.0).collect::<Vec<_>>()
        ));
    }
    let a = keep;
    let l = pairs(r#"BundledClient\s*\{\s*id:\s*"([^"]+)"\s*,\s*name:\s*"([^"]+)""#, &l);
    for (name, v) in [("Apple", &a), ("Linux", &l)] {
        if !v.is_empty() {
            c.fail(format!("expected 0 {name} product clients, found {}", v.len()));
        }
    }
    let ids = |v: &[(String, String)]| v.iter().map(|p| p.0.clone()).collect::<Vec<_>>();
    if ids(&a) != ids(&l) {
        c.fail(format!("Linux client ids or order differ from Apple: apple={:?} linux={:?}", ids(&a), ids(&l)));
    }
    for (id, name) in &l {
        if let Some((_, an)) = a.iter().find(|p| &p.0 == id) {
            if an != name {
                c.fail(format!("display name mismatch for {id}: apple={an:?} linux={name:?}"));
            }
        }
    }
    Ok(format!("{} clients", l.len()))
}

/// The machine profile model serializes the `wawona.machineProfiles.v1` keys
/// the Swift Codable types use, irregular acronym casing included.
pub fn machines_parity(c: &mut Check, _: &Opts) -> Result<String> {
    c.need(
        "src/linux/machine_profile.rs",
        &["crate::domain::machine_profile"],
        "the Linux model re-exports the shared one",
    );
    let model = "src/domain/machine_profile.rs";
    c.need(model, &["Native", "SshWaypipe", "SshTerminal", "VirtualMachine", "Container"], "MachineType variant");
    c.need(model, &["rename_all = \"snake_case\""], "MachineType serializes as the Swift rawValues");
    c.need(
        model,
        &[
            "\"type\"",
            "\"sshHost\"",
            "\"sshUser\"",
            "\"sshPort\"",
            "\"sshPassword\"",
            "\"remoteCommand\"",
            "\"runtimeOverrides\"",
            "\"executablePath\"",
            "\"autoLaunch\"",
            "\"displayName\"",
        ],
        "profile JSON key",
    );
    c.need(
        model,
        &[
            "\"vulkanDriver\"",
            "\"openGLDriver\"",
            "\"dmabufEnabled\"",
            "\"inputProfile\"",
            "\"bundledAppID\"",
            "\"waypipeEnabled\"",
            "\"forceSSD\"",
            "\"renderMacOSPointer\"",
            "\"autoScale\"",
            "\"waylandDisplay\"",
            "\"colorOperations\"",
            "\"waypipeSSHPassword\"",
            "\"logLevel\"",
            "\"shakeToCloseEnabled\"",
            "\"swipeBackToCloseEnabled\"",
        ],
        "runtime override JSON key",
    );
    c.need(
        "src/linux/profile_store.rs",
        &["wawona.machineProfiles.v1", "machine-profiles-v1.json", "migrate_from_legacy"],
        "the store persists the canonical key and migrates the legacy config",
    );
    Ok("wawona.machineProfiles.v1".into())
}

/// The Linux user units exec the installed binaries (never `nix run`), target
/// the graphical session, and autostart the compositor host only.
pub fn package_wiring(c: &mut Check, _: &Opts) -> Result<String> {
    for f in ["src/linux/service.rs", "src/bin/wawona-linux-tray.rs"] {
        c.forbid(f, &["/home/alex/Wawona", "nix run", "flake_ref", ".nix-profile"], "units exec installed binaries");
    }
    let service = c.text("src/linux/service.rs").unwrap_or_default();
    if service.lines().any(|l| l.contains("WantedBy=default.target") && !l.contains("assert")) {
        c.fail("src/linux/service.rs must use WantedBy=graphical-session.target, not default.target");
    }
    c.need(
        "src/linux/service.rs",
        &["render_autostart_desktop", "wawona-linux-compositor-host", "fn resolve_bin_dir"],
        "autostart targets the compositor host",
    );
    Ok("units exec installed binaries".into())
}
