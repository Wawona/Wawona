//! Thin C trampoline for hosts that do not yet import generated UniFFI Swift.
//! Policy lives in `domain`. This is not `WWNCore*`.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use super::machine_profile::MachineProfile;
use super::profile_store::ProfileDocument;
use super::validation::{
    normalize_ssh_port, sanitize_ssh_host, split_ssh_host_and_port, validate_editor,
    validate_profile, EditorStateView,
};

fn cstr_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

fn to_cstring(s: String) -> *mut c_char {
    CString::new(s)
        .map(|c| c.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn wawona_domain_string_free(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            drop(CString::from_raw(s));
        }
    }
}

/// Decode a `wawona.machineProfiles.v1` JSON array. Returns a JSON array
/// (igetty rows dropped) or null on error.
#[no_mangle]
pub extern "C" fn wawona_profiles_v1_decode(json: *const c_char) -> *mut c_char {
    let Some(text) = cstr_to_str(json) else {
        return std::ptr::null_mut();
    };
    match ProfileDocument::from_json(text).and_then(|d| d.to_json()) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Insert or replace one profile in a v1 array. Returns the new array JSON,
/// or null on validation / JSON error (igetty is dropped, not inserted).
#[no_mangle]
pub extern "C" fn wawona_profiles_v1_put(
    list_json: *const c_char,
    profile_json: *const c_char,
) -> *mut c_char {
    let Some(list) = cstr_to_str(list_json) else {
        return std::ptr::null_mut();
    };
    let Some(profile_text) = cstr_to_str(profile_json) else {
        return std::ptr::null_mut();
    };
    let mut doc = match ProfileDocument::from_json(list) {
        Ok(d) => d,
        Err(_) => return std::ptr::null_mut(),
    };
    let profile: MachineProfile = match serde_json::from_str(profile_text) {
        Ok(p) => p,
        Err(_) => return std::ptr::null_mut(),
    };
    if doc.put(profile).is_err() {
        return std::ptr::null_mut();
    }
    match doc.to_json() {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn wawona_profiles_v1_delete(
    list_json: *const c_char,
    id: *const c_char,
) -> *mut c_char {
    let Some(list) = cstr_to_str(list_json) else {
        return std::ptr::null_mut();
    };
    let Some(id) = cstr_to_str(id) else {
        return std::ptr::null_mut();
    };
    let mut doc = match ProfileDocument::from_json(list) {
        Ok(d) => d,
        Err(_) => return std::ptr::null_mut(),
    };
    doc.delete(id);
    match doc.to_json() {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Empty string means ok. Non-empty is an error token. Null is a bad pointer.
#[no_mangle]
pub extern "C" fn wawona_profiles_v1_validate(profile_json: *const c_char) -> *mut c_char {
    let Some(text) = cstr_to_str(profile_json) else {
        return std::ptr::null_mut();
    };
    let profile: MachineProfile = match serde_json::from_str(text) {
        Ok(p) => p,
        Err(e) => return to_cstring(e.to_string()),
    };
    match validate_profile(&profile) {
        Ok(()) => to_cstring(String::new()),
        Err(msg) => to_cstring(msg),
    }
}

#[no_mangle]
pub extern "C" fn wawona_editor_sanitize_ssh_host(raw: *const c_char) -> *mut c_char {
    let Some(text) = cstr_to_str(raw) else {
        return to_cstring(String::new());
    };
    to_cstring(sanitize_ssh_host(text))
}

#[no_mangle]
pub extern "C" fn wawona_editor_normalize_ssh_port(raw: *const c_char, fallback: i32) -> i32 {
    let Some(text) = cstr_to_str(raw) else {
        return fallback;
    };
    normalize_ssh_port(text, fallback)
}

/// JSON `{"host":"...","port":N}`. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_editor_split_ssh_host_port(
    raw_host: *const c_char,
    raw_port: *const c_char,
    fallback: i32,
) -> *mut c_char {
    let host = cstr_to_str(raw_host).unwrap_or("");
    let port = cstr_to_str(raw_port);
    let split = split_ssh_host_and_port(host, port, fallback);
    match serde_json::to_string(&serde_json::json!({
        "host": split.host,
        "port": split.port,
    })) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JSON array of issue raw values (`missingName`, …).
#[no_mangle]
pub extern "C" fn wawona_editor_validate(
    name: *const c_char,
    type_raw: *const c_char,
    ssh_host: *const c_char,
    ssh_user: *const c_char,
    ssh_port_text: *const c_char,
) -> *mut c_char {
    let name = cstr_to_str(name).unwrap_or("");
    let type_raw = cstr_to_str(type_raw).unwrap_or("native");
    let ssh_host = cstr_to_str(ssh_host).unwrap_or("");
    let ssh_user = cstr_to_str(ssh_user).unwrap_or("");
    let ssh_port_text = cstr_to_str(ssh_port_text).unwrap_or("");
    let issues = validate_editor(EditorStateView {
        name,
        type_raw,
        ssh_host,
        ssh_user,
        ssh_port_text,
    });
    let tokens: Vec<&str> = issues.iter().map(|i| i.as_str()).collect();
    match serde_json::to_string(&tokens) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Comma-separated settings sidebar slugs for `host` (`macos`, `ios`, …).
/// Caller frees with `wawona_domain_string_free`. Empty string if unknown host.
#[no_mangle]
pub extern "C" fn wawona_settings_visible_sections(host: *const c_char) -> *mut c_char {
    let Some(slug) = cstr_to_str(host) else {
        return to_cstring(String::new());
    };
    let Some(parsed) = super::settings_catalog::host_from_slug(slug) else {
        return to_cstring(String::new());
    };
    let joined = super::settings_catalog::visible_sections(parsed)
        .into_iter()
        .map(|s| s.slug())
        .collect::<Vec<_>>()
        .join(",");
    to_cstring(joined)
}

/// Comma-separated allowed Vulkan drivers for `host`.
/// Caller frees with `wawona_domain_string_free`. Empty string if unknown host.
#[no_mangle]
pub extern "C" fn wawona_settings_allowed_vulkan_drivers(host: *const c_char) -> *mut c_char {
    let Some(slug) = cstr_to_str(host) else {
        return to_cstring(String::new());
    };
    let Some(parsed) = super::settings_catalog::host_from_slug(slug) else {
        return to_cstring(String::new());
    };
    let joined = super::settings_catalog::allowed_vulkan_drivers(parsed).join(",");
    to_cstring(joined)
}

/// Vulkan ICD name `host` loads on OS major `os_major` (`kosmickrisp`,
/// `moltenvk`, `system`). Empty when the host has no Vulkan or is unknown.
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_settings_forced_vulkan_icd(
    host: *const c_char,
    os_major: u32,
) -> *mut c_char {
    let icd = cstr_to_str(host)
        .and_then(super::settings_catalog::host_from_slug)
        .and_then(|h| super::settings_catalog::forced_vulkan_icd(h, os_major))
        .unwrap_or("");
    to_cstring(icd.to_string())
}

/// Comma-separated allowed OpenGL drivers for `host`.
/// Caller frees with `wawona_domain_string_free`. Empty string if unknown host.
#[no_mangle]
pub extern "C" fn wawona_settings_allowed_opengl_drivers(host: *const c_char) -> *mut c_char {
    let Some(slug) = cstr_to_str(host) else {
        return to_cstring(String::new());
    };
    let Some(parsed) = super::settings_catalog::host_from_slug(slug) else {
        return to_cstring(String::new());
    };
    let joined = super::settings_catalog::allowed_opengl_drivers(parsed).join(",");
    to_cstring(joined)
}

/// Four-state gate: `available`, `planned`, `blocked`, or `forbidden`.
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_capability_gate(
    platform: *const c_char,
    feature: *const c_char,
) -> *mut c_char {
    let Some(platform) = cstr_to_str(platform) else {
        return to_cstring(String::from("forbidden"));
    };
    let Some(feature) = cstr_to_str(feature) else {
        return to_cstring(String::from("forbidden"));
    };
    to_cstring(super::capabilities::gate(platform, feature).to_string())
}

/// 1 if `key` is a UserDefaults key mirrored through CloudKit.
#[no_mangle]
pub extern "C" fn wawona_cloud_sync_is_synced_key(key: *const c_char) -> i32 {
    cstr_to_str(key).map_or(0, |k| {
        i32::from(super::cloud_sync::is_synced_defaults_key(k))
    })
}

/// 1 if a HOME-relative path (`/` separators) must not be mirrored.
#[no_mangle]
pub extern "C" fn wawona_cloud_sync_home_path_excluded(rel: *const c_char) -> i32 {
    cstr_to_str(rel).map_or(1, |r| i32::from(super::cloud_sync::home_path_excluded(r)))
}

#[no_mangle]
pub extern "C" fn wawona_cloud_sync_home_max_file_bytes() -> u64 {
    super::cloud_sync::HOME_MAX_FILE_BYTES
}

#[no_mangle]
pub extern "C" fn wawona_cloud_sync_home_max_files() -> u32 {
    super::cloud_sync::HOME_MAX_FILES
}

/// 1 when the cloud copy should replace the local one.
#[no_mangle]
pub extern "C" fn wawona_cloud_sync_prefer_remote(
    local_modified_ms: i64,
    remote_modified_ms: i64,
    local_ever_synced: i32,
) -> i32 {
    i32::from(super::cloud_sync::prefer_remote(
        local_modified_ms,
        remote_modified_ms,
        local_ever_synced != 0,
    ))
}

/// Profiles JSON with passwords and passphrases removed. NULL on bad JSON.
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_cloud_sync_redact_profiles(json: *const c_char) -> *mut c_char {
    let Some(json) = cstr_to_str(json) else {
        return std::ptr::null_mut();
    };
    match super::cloud_sync::redact_profiles_json(json) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Cloud profiles applied onto local, keeping local secrets. NULL on bad
/// JSON. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_cloud_sync_merge_profiles(
    local: *const c_char,
    remote: *const c_char,
    bootstrap: i32,
) -> *mut c_char {
    let (Some(local), Some(remote)) = (cstr_to_str(local), cstr_to_str(remote)) else {
        return std::ptr::null_mut();
    };
    match super::cloud_sync::merge_remote_profiles_json(local, remote, bootstrap != 0) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}

/// 1 if launchd should set `KeepAlive` for this role.
/// Roles: 1 compositor host, 2 menu bar, 3 login `open`. Unknown is 0.
/// The host and menu bar stay up. The login `open` job must not.
#[no_mangle]
pub extern "C" fn wawona_launch_agent_keep_alive(role: i32) -> i32 {
    let Some(role) = super::quit_policy::LaunchAgentRole::from_code(role) else {
        return 0;
    };
    i32::from(super::quit_policy::keep_alive(role))
}

/// 1 if the compositor host should open the Machines window on reopen.
#[no_mangle]
pub extern "C" fn wawona_host_reopen_opens_ui() -> i32 {
    i32::from(super::quit_policy::host_reopen_opens_ui())
}

/// 1 if a peer accepts connect on this Unix Wayland socket path (#223).
#[no_mangle]
pub extern "C" fn wawona_wayland_socket_is_live(path: *const c_char) -> i32 {
    let Some(path) = cstr_to_str(path) else {
        return 0;
    };
    i32::from(super::quit_policy::wayland_socket_is_live(
        std::path::Path::new(path),
    ))
}

/// 1 if this client / bundled id is forbidden as a Machines profile.
#[no_mangle]
pub extern "C" fn wawona_session_is_forbidden_client_id(id: *const c_char) -> i32 {
    let Some(id) = cstr_to_str(id) else {
        return 0;
    };
    i32::from(super::validation::is_forbidden_machines_client_id(id))
}

/// Parse Darwin argv (NUL-separated list in one C string, or JSON string array).
/// When `argc` > 0, `argv` is a classic C argv (argv[0] skipped).
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_darwin_cli_parse(argc: i32, argv: *const *const c_char) -> *mut c_char {
    if argc <= 1 || argv.is_null() {
        return to_cstring(super::darwin_cli::parse_to_json(&[]));
    }
    let mut args = Vec::new();
    for i in 1..argc as isize {
        let ptr = unsafe { *argv.offset(i) };
        if let Some(s) = cstr_to_str(ptr) {
            args.push(s.to_string());
        }
    }
    to_cstring(super::darwin_cli::parse_to_json(&args))
}

/// Full Darwin CLI help. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_darwin_cli_help() -> *mut c_char {
    to_cstring(super::darwin_cli::help_text().to_string())
}

/// Bundled client catalog JSON. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_client_catalog_json() -> *mut c_char {
    to_cstring(super::client_catalog::catalog_json())
}

/// Pref key defaults JSON. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_prefs_defaults_json() -> *mut c_char {
    to_cstring(super::prefs_keys::defaults_json())
}

/// First-launch welcome title. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_welcome_title() -> *mut c_char {
    to_cstring(super::welcome_copy::TITLE.to_string())
}

/// First-launch welcome message. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_welcome_message() -> *mut c_char {
    to_cstring(super::welcome_copy::MESSAGE.to_string())
}

/// First-launch welcome dismiss button. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_welcome_continue() -> *mut c_char {
    to_cstring(super::welcome_copy::CONTINUE.to_string())
}

/// Comma-separated pref keys. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_prefs_keys_csv() -> *mut c_char {
    to_cstring(super::prefs_keys::all_keys_csv())
}

/// Resolve compositor backend JSON `{"backend":"wayland"|"drm"|"auto"}`.
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_launch_resolve_backend(
    pref: *const c_char,
    classic_own_display: i32,
    cli_override: *const c_char,
) -> *mut c_char {
    let pref = cstr_to_str(pref).unwrap_or("auto");
    let cli = cstr_to_str(cli_override);
    to_cstring(super::launch_resolve::resolve_backend_json(
        pref,
        classic_own_display != 0,
        cli,
    ))
}

/// Nested cursor policy JSON. Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_launch_nested_cursor_policy(
    is_nested_compositor: i32,
    show_virtual_cursor: i32,
) -> *mut c_char {
    to_cstring(super::launch_resolve::nested_cursor_json(
        is_nested_compositor != 0,
        show_virtual_cursor != 0,
    ))
}

/// Session input policy JSON (touch / cursor / grab). Caller frees with
/// `wawona_domain_string_free`. `surface`: primary | limited_touch | pointer_remote.
#[no_mangle]
pub extern "C" fn wawona_launch_session_input_policy(
    is_nested_compositor: i32,
    show_virtual_cursor: i32,
    touch_input_override: *const c_char,
    surface: *const c_char,
) -> *mut c_char {
    use super::launch_resolve::PresentSurfaceClass;
    let touch = cstr_to_str(touch_input_override);
    let surface = match cstr_to_str(surface)
        .unwrap_or("primary")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "limited_touch" | "limited" | "carplay" => PresentSurfaceClass::LimitedTouch,
        "pointer_remote" | "airplay" | "remote" => PresentSurfaceClass::PointerRemote,
        _ => PresentSurfaceClass::Primary,
    };
    to_cstring(super::launch_resolve::session_input_json(
        is_nested_compositor != 0,
        show_virtual_cursor != 0,
        touch,
        surface,
    ))
}

/// Filter Tab Overview titles. `titles_json` is a JSON string array.
/// Returns a JSON array of matching indices, or null on parse error.
/// Caller frees with `wawona_domain_string_free`.
#[no_mangle]
pub extern "C" fn wawona_tab_overview_filter_indices(
    query: *const c_char,
    titles_json: *const c_char,
) -> *mut c_char {
    let q = cstr_to_str(query).unwrap_or("");
    let Some(titles_text) = cstr_to_str(titles_json) else {
        return std::ptr::null_mut();
    };
    let titles: Vec<String> = match serde_json::from_str(titles_text) {
        Ok(v) => v,
        Err(_) => return std::ptr::null_mut(),
    };
    let indices = super::tab_overview::filter_indices(q, &titles);
    match serde_json::to_string(&indices) {
        Ok(out) => to_cstring(out),
        Err(_) => std::ptr::null_mut(),
    }
}
