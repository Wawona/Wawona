//! Runtime directory and xkb database lookup shared by the desktop host and the
//! embedded presenter. Plain std code, so it is tested on every host.

use std::path::{Path, PathBuf};

/// The xkeyboard-config root the Smithay core needs: WAWONA_XKB_DATAROOT,
/// then beside the executable, then the source tree.
pub fn find_xkb_root() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(configured) = std::env::var_os("WAWONA_XKB_DATAROOT") {
        candidates.push(PathBuf::from(configured));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("xkb"));
            candidates.push(dir.join("share").join("xkb"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("third_party").join("xkb"));
        candidates.push(cwd.join("xkb"));
    }
    candidates.into_iter().find_map(|path| xkb_root(&path))
}

fn xkb_root(path: &Path) -> Option<PathBuf> {
    if !path.join("rules").is_dir() {
        return None;
    }
    let absolute = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    Some(without_verbatim_prefix(absolute))
}

/// The C runtime cannot open \\?\ paths, so the canonical path is unwrapped.
pub fn without_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(stripped) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{stripped}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(stripped) => PathBuf::from(stripped),
        None => path,
    }
}

/// The rule the desktop host applies to WAYLAND_DISPLAY in a machine session.
pub fn display_basename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

/// %LOCALAPPDATA%\Wawona, or the temp directory when it is not set.
pub fn runtime_dir() -> PathBuf {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("Wawona");
    }
    std::env::temp_dir().join("Wawona")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_prefixes_are_unwrapped() {
        assert_eq!(
            without_verbatim_prefix(PathBuf::from(r"\\?\C:\Wawona\xkb")),
            PathBuf::from(r"C:\Wawona\xkb")
        );
        assert_eq!(
            without_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\xkb")),
            PathBuf::from(r"\\server\share\xkb")
        );
        assert_eq!(
            without_verbatim_prefix(PathBuf::from("/usr/share/xkb")),
            PathBuf::from("/usr/share/xkb")
        );
    }

    #[test]
    fn an_xkb_root_needs_rules() {
        let dir = std::env::temp_dir().join(format!("wawona-xkb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        assert_eq!(xkb_root(&dir), None);
        assert!(std::fs::create_dir_all(dir.join("rules")).is_ok());
        assert!(xkb_root(&dir).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
