//! Product client catalog. Shared by Apple, Android, Linux.
//! Swift `ClientLauncher` and Darwin `--list-clients` read this list.
//!
//! Host-Wayland: no bundled shell, terminal, wasm Runtime, or CLI utilities
//! (fastfetch, uutils, …). Machines profiles point at guest / remote apps.
//! Wawona CLI on supported platforms is machine control only.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClientPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub executable: &'static str,
    pub requires_gpu: bool,
    pub requires_wasm: bool,
}

/// Empty keep-set. Profiles are user/pairing-authored, not seeded CLIs.
pub const ALL_PRESETS: &[ClientPreset] = &[];

/// JSON array of `{id,display_name,executable,requires_gpu,requires_wasm}`.
pub fn catalog_json() -> String {
    #[derive(Serialize)]
    struct Row<'a> {
        id: &'a str,
        display_name: &'a str,
        executable: &'a str,
        requires_gpu: bool,
        requires_wasm: bool,
    }
    let rows: Vec<Row> = ALL_PRESETS
        .iter()
        .map(|p| Row {
            id: p.id,
            display_name: p.display_name,
            executable: p.executable,
            requires_gpu: p.requires_gpu,
            requires_wasm: p.requires_wasm,
        })
        .collect();
    serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into())
}

pub fn display_name(id: &str) -> Option<&'static str> {
    let trimmed = id.trim();
    ALL_PRESETS
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case(trimmed))
        .map(|p| p.display_name)
}
