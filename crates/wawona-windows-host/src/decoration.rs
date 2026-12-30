//! Per-window decoration mode applied to a native HWND.
//!
//! The Smithay core is the negotiation authority. This module only maps the
//! committed mode onto Win32 styles. It does not invent a second policy.

use wawona::DecorationMode;

/// Shared machine contract. `forceSSD` true forces server decorations.
/// Any other value leaves the core default: honor the client, fall back to CSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostDecorationPolicy {
    Auto,
    PreferClient,
    PreferServer,
    ForceServer,
}

impl HostDecorationPolicy {
    pub fn from_env() -> Self {
        if env_flag("WWN_FORCE_SSD") || env_flag("WAWONA_FORCE_SSD") {
            return Self::ForceServer;
        }
        match std::env::var("WWN_DECORATION_POLICY")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "force-ssd" | "ssd" | "force-server" => Self::ForceServer,
            "prefer-server" => Self::PreferServer,
            "prefer-client" | "csd" => Self::PreferClient,
            _ => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::PreferClient => "prefer-client",
            Self::PreferServer => "prefer-server",
            Self::ForceServer => "force-ssd",
        }
    }
}

fn env_flag(name: &str) -> bool {
    matches!(
        std::env::var(name)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub fn mode_label(mode: DecorationMode) -> &'static str {
    match mode {
        DecorationMode::ClientSide => "csd",
        DecorationMode::ServerSide => "ssd",
    }
}

/// Default when the client has not committed a decoration configure yet.
/// Auto and prefer-client follow the core default of client-side decorations.
pub fn initial_mode(policy: HostDecorationPolicy) -> DecorationMode {
    match policy {
        HostDecorationPolicy::ForceServer | HostDecorationPolicy::PreferServer => {
            DecorationMode::ServerSide
        }
        HostDecorationPolicy::Auto | HostDecorationPolicy::PreferClient => {
            DecorationMode::ClientSide
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_and_prefer_client_start_client_side() {
        assert_eq!(
            initial_mode(HostDecorationPolicy::Auto),
            DecorationMode::ClientSide
        );
        assert_eq!(
            initial_mode(HostDecorationPolicy::PreferClient),
            DecorationMode::ClientSide
        );
    }

    #[test]
    fn server_policies_start_server_side() {
        assert_eq!(
            initial_mode(HostDecorationPolicy::ForceServer),
            DecorationMode::ServerSide
        );
        assert_eq!(
            initial_mode(HostDecorationPolicy::PreferServer),
            DecorationMode::ServerSide
        );
    }
}
