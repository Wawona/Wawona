//! Build slices: an Xcode PLATFORM_NAME, `iphoneos-modeb`, `android` or `linux`.

use anyhow::{bail, Result};

pub struct Slice {
    pub name: &'static str,
    pub triple: &'static str,
    /// clang target prefix and Xcode SDK name; `None` off Apple.
    pub apple: Option<Apple>,
    pub min_os: &'static str,
    pub features: &'static [&'static str],
    /// A cdylib needs every framework the app links, so Apple-mobile builds
    /// make only the static archive Xcode links.
    pub cdylib: bool,
}

/// Single native Android ABI for source builds. ARM64 is the existing device
/// slice; x86_64 is separate emulator engineering, never ARM translation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidAbi { Arm64, X86_64 }

impl AndroidAbi {
    pub const fn apk_abi(self) -> &'static str {
        match self { Self::Arm64 => "arm64-v8a", Self::X86_64 => "x86_64" }
    }
    pub const fn slice_name(self) -> &'static str {
        match self { Self::Arm64 => "android", Self::X86_64 => "android-x86_64" }
    }
    pub const fn triple(self) -> &'static str {
        match self { Self::Arm64 => "aarch64-linux-android", Self::X86_64 => "x86_64-linux-android" }
    }
    pub const fn machine(self) -> u16 {
        match self { Self::Arm64 => 183, Self::X86_64 => 62 }
    }
    pub fn validate_shared(self, bytes: &[u8]) -> Result<()> {
        if bytes.len() < 64 || bytes[..7] != [0x7f, b'E', b'L', b'F', 2, 1, 1]
            || u16::from_le_bytes([bytes[16], bytes[17]]) != 3
            || u16::from_le_bytes([bytes[18], bytes[19]]) != self.machine()
        {
            bail!("expected Android {} ELF64 shared object (ET_DYN, machine {})", self.apk_abi(), self.machine());
        }
        Ok(())
    }
}

impl Slice {
    pub fn android_abi(&self) -> Option<AndroidAbi> {
        match self.name {
            "android" => Some(AndroidAbi::Arm64),
            "android-x86_64" => Some(AndroidAbi::X86_64),
            _ => None,
        }
    }
}

pub struct Apple {
    pub clang: &'static str,
    pub sdk: &'static str,
    pub deploy_var: &'static str,
    pub simulator: bool,
}

/// Host-Wayland: compositor protocols only. No waypipe / coreutils product link.
const MOBILE: &[&str] = &["smithay-protocols"];
const MODE_B: &[&str] = &["smithay-protocols", "profile-ios-mode-b"];
/// desktop-protocols: DRM, session lock, capture and XWayland globals. Mode B
/// gates compile in; the slice bundles its dylib separately.
const MACOS: &[&str] =
    &["smithay-protocols", "desktop-protocols", "profile-desktop-host", "iland-baremetal"];

const fn apple(clang: &'static str, sdk: &'static str, deploy_var: &'static str, simulator: bool) -> Option<Apple> {
    Some(Apple { clang, sdk, deploy_var, simulator })
}

pub const SLICES: &[Slice] = &[
    Slice {
        name: "macosx",
        triple: "aarch64-apple-darwin",
        apple: apple("arm64-apple-macos", "macosx", "MACOSX_DEPLOYMENT_TARGET", false),
        min_os: "26.0",
        features: MACOS,
        cdylib: true,
    },
    Slice {
        name: "iphoneos",
        triple: "aarch64-apple-ios",
        apple: apple("arm64-apple-ios", "iphoneos", "IPHONEOS_DEPLOYMENT_TARGET", false),
        min_os: "13.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "iphoneos-modeb",
        triple: "aarch64-apple-ios",
        apple: apple("arm64-apple-ios", "iphoneos", "IPHONEOS_DEPLOYMENT_TARGET", false),
        min_os: "13.0",
        features: MODE_B,
        cdylib: false,
    },
    Slice {
        name: "iphonesimulator",
        triple: "aarch64-apple-ios-sim",
        apple: apple("arm64-apple-ios", "iphonesimulator", "IPHONEOS_DEPLOYMENT_TARGET", true),
        min_os: "13.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "appletvos",
        triple: "aarch64-apple-tvos",
        apple: apple("arm64-apple-tvos", "appletvos", "TVOS_DEPLOYMENT_TARGET", false),
        min_os: "17.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "appletvsimulator",
        triple: "aarch64-apple-tvos-sim",
        apple: apple("arm64-apple-tvos", "appletvsimulator", "TVOS_DEPLOYMENT_TARGET", true),
        min_os: "17.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "xros",
        triple: "aarch64-apple-visionos",
        apple: apple("arm64-apple-xros", "xros", "XROS_DEPLOYMENT_TARGET", false),
        min_os: "26.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "xrsimulator",
        triple: "aarch64-apple-visionos-sim",
        apple: apple("arm64-apple-xros", "xrsimulator", "XROS_DEPLOYMENT_TARGET", true),
        min_os: "26.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "watchos",
        triple: "aarch64-apple-watchos",
        apple: apple("arm64-apple-watchos", "watchos", "WATCHOS_DEPLOYMENT_TARGET", false),
        min_os: "10.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "watchsimulator",
        triple: "aarch64-apple-watchos-sim",
        apple: apple("arm64-apple-watchos", "watchsimulator", "WATCHOS_DEPLOYMENT_TARGET", true),
        min_os: "10.0",
        features: MOBILE,
        cdylib: false,
    },
    Slice {
        name: "android",
        triple: "aarch64-linux-android",
        apple: None,
        min_os: "24",
        features: &["smithay-protocols"],
        cdylib: true,
    },
    Slice {
        name: "android-x86_64",
        triple: "x86_64-linux-android",
        apple: None,
        min_os: "24",
        features: &["smithay-protocols"],
        cdylib: true,
    },
    Slice {
        name: "linux",
        triple: "",
        apple: None,
        min_os: "",
        features: &["smithay-protocols", "desktop-protocols"],
        cdylib: true,
    },
];

pub fn get(name: &str) -> Result<&'static Slice> {
    match SLICES.iter().find(|s| s.name == name) {
        Some(s) => Ok(s),
        None => bail!("unknown slice {name}; one of: {}", SLICES.iter().map(|s| s.name).collect::<Vec<_>>().join(" ")),
    }
}

/// The slice whose prebuilt dependencies a build slice reads.
pub fn deps_name(name: &str) -> &str {
    if name == "iphoneos-modeb" {
        "iphoneos"
    } else {
        name
    }
}


#[cfg(test)]
#[test]
fn android_abi_slices_are_distinct_and_closed() {
    for abi in [AndroidAbi::Arm64, AndroidAbi::X86_64] {
        let slice = get(abi.slice_name()).unwrap();
        assert_eq!(slice.triple, abi.triple());
        assert_eq!(slice.android_abi(), Some(abi));
        assert_eq!(deps_name(abi.slice_name()), abi.slice_name());
    }
    assert_ne!(AndroidAbi::Arm64.machine(), AndroidAbi::X86_64.machine());
    assert!(get("android-x86").is_err());
}
