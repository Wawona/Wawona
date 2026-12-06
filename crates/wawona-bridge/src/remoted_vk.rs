//! Remoted Vulkan ICD outline (virland guest ICD model).
//!
//! Guest Vulkan calls serialize to the host; host executes on KosmicKrisp
//! (OS 26+) or MoltenVK (&lt;26). Swapchain images become IOSurfaces presented
//! into rootless windows.
//!
//! This module defines the ABI stubs. Full ICD lives in a later Mesa/ICD
//! build under `cargo xtask gfx`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VkRemoteHeader {
    pub op: u32,
    pub handle: u64,
    pub payload_len: u32,
}

/// Host-side ICD opcodes (subset).
#[repr(u32)]
#[derive(Debug, Clone, Copy)]
pub enum VkRemoteOp {
    CreateInstance = 1,
    CreateDevice = 2,
    CreateSwapchain = 3,
    QueuePresent = 4,
    Destroy = 5,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwapchainPresentRemote {
    pub surface_id: u64,
    pub image_index: u32,
    /// Host IOSurface id when already imported; else pool offset.
    pub iosurface_id: Option<u64>,
    pub pool_offset: Option<u64>,
    pub width: u32,
    pub height: u32,
    pub frame_seq: u64,
}

/// Select host ICD name for the running Apple OS major version.
pub fn forced_host_icd_name(os_major: u32) -> &'static str {
    if os_major >= 26 {
        "kosmickrisp"
    } else {
        "moltenvk"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icd_by_os() {
        assert_eq!(forced_host_icd_name(25), "moltenvk");
        assert_eq!(forced_host_icd_name(26), "kosmickrisp");
        assert_eq!(forced_host_icd_name(27), "kosmickrisp");
    }
}
