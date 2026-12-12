// Shared native-slice link metadata. `build.rs` and `xtask` both include this
// file. It reads `slice.json` `lib_dirs` only. It does not name a library.

use std::path::Path;

pub fn lib_dirs(slice_json: &str) -> Result<Vec<String>, String> {
    let start = slice_json
        .find("\"lib_dirs\"")
        .ok_or_else(|| "slice.json has no lib_dirs".to_string())?;
    let rest = &slice_json[start..];
    let open = rest.find('[').ok_or_else(|| "lib_dirs is not an array".to_string())?;
    let close = rest[open..].find(']').ok_or_else(|| "lib_dirs array is truncated".to_string())?;
    let body = &rest[open + 1..open + close];
    let mut dirs = Vec::new();
    for part in body.split('"') {
        if part.starts_with('/') {
            reject_unmanaged_prefix(part)?;
            dirs.push(part.to_string());
        }
    }
    if dirs.is_empty() {
        return Err("lib_dirs is empty".into());
    }
    Ok(dirs)
}

/// Colon-separated `DYLD_LIBRARY_PATH` for the slice. Same semantics as
/// `lib_dirs`; used by `.cargo/slice-run.sh` via the generated sidecar file.
pub fn dyld_library_path(slice_json: &str) -> Result<String, String> {
    Ok(lib_dirs(slice_json)?.join(":"))
}

pub fn reject_unmanaged_prefix(dir: &str) -> Result<(), String> {
    const BLOCKED: &[&str] = &["/opt/homebrew/", "/usr/local/", "/opt/local/", "/nix/store/"];
    for prefix in BLOCKED {
        if dir.starts_with(prefix) {
            return Err(format!(
                "refusing unmanaged library path {dir}. Use the slice from `cargo xtask deps get`."
            ));
        }
    }
    Ok(())
}

/// Mach-O 64-bit cputype, or an error when the file is not a thin 64-bit image.
pub fn macho_arch(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.len() < 8 {
        return Err("short mach-o".into());
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    if magic != 0xfeed_facf {
        return Err("not a thin 64-bit mach-o".into());
    }
    let cpu = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    match cpu {
        0x0100_000c => Ok("aarch64"),
        0x0100_0007 => Ok("x86_64"),
        other => Err(format!("unsupported mach-o cputype {other:#x}")),
    }
}

pub fn require_arch(target_arch: &str, file_arch: &str) -> Result<(), String> {
    if target_arch == file_arch {
        Ok(())
    } else {
        Err(format!(
            "native library architecture is {file_arch}; this build is {target_arch}"
        ))
    }
}

#[allow(dead_code)]
pub fn dylib_install_name(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 32 || u32::from_le_bytes(bytes[0..4].try_into().ok()?) != 0xfeed_facf {
        return None;
    }
    let ncmds = u32::from_le_bytes(bytes[16..20].try_into().ok()?) as usize;
    let mut off = 32usize;
    for _ in 0..ncmds {
        if off + 8 > bytes.len() {
            return None;
        }
        let cmd = u32::from_le_bytes(bytes[off..off + 4].try_into().ok()?);
        let size = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().ok()?) as usize;
        if size < 8 || off + size > bytes.len() {
            return None;
        }
        if cmd == 0xd && size >= 24 {
            let name_off = u32::from_le_bytes(bytes[off + 8..off + 12].try_into().ok()?) as usize;
            if name_off < size {
                let start = off + name_off;
                let end = bytes[start..off + size].iter().position(|b| *b == 0).map(|n| start + n)?;
                return Some(String::from_utf8_lossy(&bytes[start..end]).into_owned());
            }
        }
        off += size;
    }
    None
}

pub fn first_macho(dir: &Path) -> Option<Vec<u8>> {
    let rd = std::fs::read_dir(dir).ok()?;
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".dylib") && !name.ends_with(".so") {
            continue;
        }
        let mut bytes = vec![0u8; 8];
        let mut file = match std::fs::File::open(entry.path()) {
            Ok(file) => file,
            Err(_) => continue,
        };
        use std::io::Read;
        if file.read_exact(&mut bytes).is_ok() {
            return Some(bytes);
        }
    }
    None
}
