//! Product keep-set client catalog. Shared by Apple, Android, Linux.
//! Swift `ClientLauncher` and Darwin `--list-clients` read this list.
//! Wawona bundles no Wayland clients or compositors. Remote guests attach
//! through the bridge.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ClientPreset {
    pub id: &'static str,
    pub display_name: &'static str,
    pub executable: &'static str,
    pub requires_gpu: bool,
    pub requires_wasm: bool,
}

/// Product keep-set only. Never include modeb-tty, igetty, or any Wayland client.
pub const ALL_PRESETS: &[ClientPreset] = &[
    ClientPreset {
        id: "wawona-shell",
        display_name: "Native Shell",
        executable: "wawona-shell",
        requires_gpu: false,
        requires_wasm: false,
    },
    ClientPreset {
        id: "wawona-wasm",
        display_name: "Hello WASI GUI / Runtime (.wasm)",
        executable: "wasm",
        requires_gpu: false,
        requires_wasm: true,
    },
];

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
