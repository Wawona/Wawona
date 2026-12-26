use smithay::input::keyboard::xkb;
use std::os::unix::io::{AsRawFd, RawFd};
use std::sync::Arc;

/// Wrapper around xkb_context to ensure it's shared properly
pub struct XkbContext {
    pub context: xkb::Context,
}

unsafe impl Send for XkbContext {}
unsafe impl Sync for XkbContext {}

impl std::fmt::Debug for XkbContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XkbContext").finish()
    }
}

impl Default for XkbContext {
    fn default() -> Self {
        Self::new()
    }
}

impl XkbContext {
    pub fn new() -> Self {
        // On iOS the Nix-compiled default include path (/nix/store/.../share/X11/xkb)
        // does not exist inside the app sandbox.  xkb_context_new() returns NULL when
        // it cannot add the default include path, which causes a crash later.
        // Use NO_DEFAULT_INCLUDES so the context is always valid; keymap loading from
        // names will fail gracefully and we fall back to MINIMAL_KEYMAP.
        // The linked libxkbcommon may have a compiled include path from the
        // machine that built it. Do not consult that path. The keymap database
        // is the bundle directory selected by `ensure_xkb_data_root`.
        let flags = xkb::CONTEXT_NO_DEFAULT_INCLUDES;

        Self {
            context: xkb::Context::new(flags),
        }
    }
}

/// Result of processing a key event through XKB
#[derive(Debug, Clone)]
pub struct KeyResult {
    /// Whether modifier state changed
    pub modifiers_changed: bool,
    /// The keysym produced by this key event
    pub keysym: xkb::Keysym,
    /// UTF-8 string produced by this key (empty for non-printable keys)
    pub utf8: String,
}

/// Holds the XKB state and keymap for a seat
pub struct XkbState {
    pub context: Arc<XkbContext>,
    pub keymap: xkb::Keymap,
    pub state: xkb::State,
    pub keymap_string: String,
    keymap_file: std::fs::File,
    pub keymap_size: u32,
}

unsafe impl Send for XkbState {}

impl std::fmt::Debug for XkbState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XkbState")
            .field("keymap_size", &self.keymap_size)
            .finish()
    }
}

impl XkbState {
    pub fn new(context: Arc<XkbContext>) -> Result<Self, ()> {
        Self::new_from_names(context, "evdev", "", "us", "", None)
    }

    /// Create XKB state from specific keymap parameters.
    /// Allows runtime keymap switching by constructing a new XkbState.
    pub fn new_from_names(
        context: Arc<XkbContext>,
        rules: &str,
        model: &str,
        layout: &str,
        variant: &str,
        options: Option<String>,
    ) -> Result<Self, ()> {
        let keymap = xkb::Keymap::new_from_names(
            &context.context,
            rules,
            model,
            layout,
            variant,
            options,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or(())?;

        let state = xkb::State::new(&keymap);
        let keymap_string = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);

        let keymap_file = create_keymap_file(&keymap_string)?;
        let keymap_size = keymap_string.len() as u32;

        Ok(Self {
            context,
            keymap,
            state,
            keymap_string,
            keymap_file,
            keymap_size,
        })
    }

    /// Create XKB state from a keymap string (e.g. the MINIMAL_KEYMAP fallback).
    pub fn new_from_string(context: Arc<XkbContext>, keymap_str: &str) -> Result<Self, ()> {
        let keymap = xkb::Keymap::new_from_string(
            &context.context,
            keymap_str.to_string(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .ok_or(())?;

        let state = xkb::State::new(&keymap);
        let keymap_string = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
        let keymap_file = create_keymap_file(&keymap_string)?;
        let keymap_size = keymap_string.len() as u32;

        Ok(Self {
            context,
            keymap,
            state,
            keymap_string,
            keymap_file,
            keymap_size,
        })
    }

    pub fn keymap_file(&self) -> &std::fs::File {
        &self.keymap_file
    }

    pub fn keymap_fd(&self) -> RawFd {
        self.keymap_file.as_raw_fd()
    }

    /// Get the keymap as a string for sending to clients
    pub fn serialize_keymap(&self) -> &str {
        &self.keymap_string
    }

    /// Update modifier state directly (e.g. from platform modifier events)
    pub fn update_mask(
        &mut self,
        depressed: xkb::ModMask,
        latched: xkb::ModMask,
        locked: xkb::ModMask,
        group: xkb::LayoutIndex,
    ) {
        self.state
            .update_mask(depressed, latched, locked, 0, 0, group);
    }

    /// Process a key event through XKB. Returns keysym, UTF-8 text, and
    /// whether modifiers changed. The keycode should be the Linux evdev
    /// scancode (without the +8 offset. We apply it here).
    pub fn process_key(&mut self, keycode: u32, direction: xkb::KeyDirection) -> KeyResult {
        let xkb_keycode = xkb::Keycode::from(keycode + 8);

        let keysym = self.state.key_get_one_sym(xkb_keycode);
        let utf8 = match direction {
            xkb::KeyDirection::Down => self.state.key_get_utf8(xkb_keycode),
            _ => String::new(),
        };

        let modifiers_changed = self.state.update_key(xkb_keycode, direction) != 0;

        KeyResult {
            modifiers_changed,
            keysym,
            utf8,
        }
    }

    /// Update state from a key event (returns true if modifiers changed).
    /// Legacy method. Prefer `process_key()` for full keysym+UTF-8 support.
    pub fn update_key(&mut self, keycode: u32, direction: xkb::KeyDirection) -> bool {
        self.state.update_key((keycode + 8).into(), direction) != 0
    }

    /// Serialize modifiers for Wayland protocol (depressed, latched, locked, group)
    pub fn serialize_modifiers(&self) -> (u32, u32, u32, u32) {
        let depressed = self.state.serialize_mods(xkb::STATE_MODS_DEPRESSED);
        let latched = self.state.serialize_mods(xkb::STATE_MODS_LATCHED);
        let locked = self.state.serialize_mods(xkb::STATE_MODS_LOCKED);
        let group = self.state.serialize_layout(xkb::STATE_LAYOUT_EFFECTIVE);

        (depressed, latched, locked, group)
    }

    /// Check if a specific modifier is active
    pub fn mod_is_active(&self, name: &str) -> bool {
        // xkbcommon mod names: "Shift", "Control", "Mod1" (Alt), "Mod4" (Super)
        self.state
            .mod_name_is_active(name, xkb::STATE_MODS_EFFECTIVE)
    }
}

/// Why a directory was not accepted as the keymap database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XkbDatabaseFault {
    Missing,
    Incomplete,
    Malformed,
}

/// A directory is a keymap database only when rules, symbols, keycodes, and
/// types are all present and `rules/evdev` has xkeyboard-config rule syntax.
pub fn classify_xkb_database(path: &std::path::Path) -> Result<(), XkbDatabaseFault> {
    let rules = path.join("rules");
    if !rules.is_dir() {
        return Err(XkbDatabaseFault::Missing);
    }
    for sub in ["symbols", "keycodes", "types"] {
        if !path.join(sub).is_dir() {
            return Err(XkbDatabaseFault::Incomplete);
        }
    }
    let evdev = rules.join("evdev");
    let text = std::fs::read_to_string(&evdev).unwrap_or_default();
    if text.trim().is_empty() || !text.lines().any(|line| line.starts_with('!')) {
        return Err(XkbDatabaseFault::Malformed);
    }
    Ok(())
}

pub fn xkb_rules_present(path: &std::path::Path) -> bool {
    classify_xkb_database(path).is_ok()
}

/// Documented macOS seat default. This is evdev `us`, not a claim that the
/// host layout was read.
pub const SEAT_LAYOUT_DEFAULT: &str = "us";

/// Compile an XKB text keymap from one database directory.
///
/// The context has no default include path and no `XKB_CONFIG_ROOT`. Smithay
/// installs the returned text with `KeyboardHandle::set_keymap_from_string`.
/// Evdev keycodes match the seat's existing inject path (evdev code plus 8):
/// `<AD01>` is keycode 24.
pub fn compile_bundled_keymap(
    root: &std::path::Path,
    layout: &str,
    variant: &str,
) -> Result<String, XkbDatabaseFault> {
    classify_xkb_database(root)?;
    let mut context = xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES);
    if !context.include_path_append(root) {
        return Err(XkbDatabaseFault::Missing);
    }
    let keymap = xkb::Keymap::new_from_names(
        &context,
        "evdev",
        "pc105",
        layout,
        variant,
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .ok_or(XkbDatabaseFault::Malformed)?;
    let text = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
    if text.is_empty() || text.contains("xkb_keycodes \"minimal\"") {
        return Err(XkbDatabaseFault::Malformed);
    }
    Ok(text)
}

/// Active database selected by [`ensure_xkb_data_root`]. Bundle first;
/// lab hosts may set `WAWONA_XKB_DATAROOT` when not running inside `.app`.
pub fn active_xkb_database() -> Option<&'static std::path::Path> {
    XKB_ACTIVE_ROOT.get().map(std::path::PathBuf::as_path)
}

fn resolve_primary_xkb_database() -> Option<std::path::PathBuf> {
    if let Some(bundle) = std::env::current_exe()
        .ok()
        .as_deref()
        .and_then(bundle_xkb_dir)
    {
        return Some(bundle);
    }
    let explicit = std::env::var_os("WAWONA_XKB_DATAROOT");
    #[cfg(target_os = "linux")]
    let native = Some(std::path::Path::new("/usr/share/X11/xkb"));
    #[cfg(not(target_os = "linux"))]
    let native = None;
    resolve_non_bundle_xkb_database(explicit.as_deref(), native)
}

/// On a Linux desktop the distribution owns xkeyboard-config. An explicit
/// operator-selected database is still authoritative and fails closed when
/// invalid; never silently replace a broken explicit override.
fn resolve_non_bundle_xkb_database(
    explicit: Option<&std::ffi::OsStr>,
    native: Option<&std::path::Path>,
) -> Option<std::path::PathBuf> {
    let path = match explicit {
        Some(raw) if raw.is_empty() => return None,
        Some(raw) => std::path::PathBuf::from(raw),
        None => native?.to_path_buf(),
    };
    classify_xkb_database(&path).ok()?;
    Some(path)
}

/// Production macOS seat keymap. Fails closed. Does not return `MINIMAL_KEYMAP`.
pub fn compile_seat_keymap() -> Result<String, XkbDatabaseFault> {
    let root = active_xkb_database().ok_or(XkbDatabaseFault::Missing)?;
    compile_bundled_keymap(root, SEAT_LAYOUT_DEFAULT, "")
}

/// Keysym produced by an already compiled keymap text. Used to compare layouts.
pub fn keysym_for_keycode(keymap_text: &str, keycode: u32) -> Option<u32> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_DEFAULT_INCLUDES);
    let keymap = xkb::Keymap::new_from_string(
        &context,
        keymap_text.to_string(),
        xkb::KEYMAP_FORMAT_TEXT_V1,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )?;
    let state = xkb::State::new(&keymap);
    Some(state.key_get_one_sym(keycode.into()).raw())
}

/// Bundle-relative database next to a macOS executable: `Contents/Resources/xkb`.
pub fn bundle_xkb_dir(executable: &std::path::Path) -> Option<std::path::PathBuf> {
    let exe = executable.to_string_lossy();
    let marker = ".app/Contents/MacOS/";
    let idx = exe.find(marker)?;
    Some(std::path::PathBuf::from(&exe[..idx + 4]).join("Contents/Resources/xkb"))
}

/// True after [`ensure_xkb_data_root`] found a rules tree. A missing database
/// must not be treated as a successful keyboard init.
pub fn xkb_root_ready() -> bool {
    XKB_ROOT_READY.load(std::sync::atomic::Ordering::Acquire)
}

static XKB_ROOT_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static XKB_ACTIVE_ROOT: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Resource resolution contract (AA.04b.1a):
///
/// - **Shipped `.app`**: `Contents/Resources/xkb` is the sole authority.
///   `XKB_CONFIG_ROOT` / `WAWONA_XKB_CONFIG_ROOT` are stripped at init; a
///   mismatching override is logged and ignored so guests never see a divergent
///   rules tree.
/// - **Lab hosts** (compositor-host, probes): set `WAWONA_XKB_DATAROOT` to a
///   validated directory when the executable is not inside `.app`. This is not
///   store precedence; it is an explicit operator path for native Ports prefixes.
/// - **Linux desktop**: with no explicit DATAROOT, validate the distribution
///   database at /usr/share/X11/xkb. Other platforms retain their existing authority.
/// - **`compile_seat_keymap`** always compiles from [`active_xkb_database`], never
///   from process-default libxkbcommon includes.
///
/// Selected database. An environment override that is not this path is ignored.
#[derive(Debug, PartialEq, Eq)]
pub struct XkbChoice {
    pub root: std::path::PathBuf,
    pub ignored_override: Option<std::path::PathBuf>,
}

pub fn choose_xkb_database(
    bundle: Option<&std::path::Path>,
    override_root: Option<&std::path::Path>,
) -> Result<XkbChoice, XkbDatabaseFault> {
    let Some(bundle) = bundle else {
        return Err(XkbDatabaseFault::Missing);
    };
    classify_xkb_database(bundle)?;
    let ignored_override = override_root
        .filter(|path| *path != bundle)
        .map(std::path::Path::to_path_buf);
    Ok(XkbChoice { root: bundle.to_path_buf(), ignored_override })
}

fn apply_xkb_root(path: &std::path::Path) {
    let _ = XKB_ACTIVE_ROOT.set(path.to_path_buf());
    std::env::set_var("XKB_CONFIG_ROOT", path);
    XKB_ROOT_READY.store(true, std::sync::atomic::Ordering::Release);
    tracing::info!("xkb: using keymap database {}", path.display());
}

pub fn ensure_xkb_data_root() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let bundled = resolve_primary_xkb_database();
        let override_root = std::env::var_os("XKB_CONFIG_ROOT").map(std::path::PathBuf::from);
        std::env::remove_var("XKB_CONFIG_ROOT");
        std::env::remove_var("WAWONA_XKB_CONFIG_ROOT");
        match choose_xkb_database(bundled.as_deref(), override_root.as_deref()) {
            Ok(choice) => {
                if let Some(ignored) = &choice.ignored_override {
                    tracing::error!(
                        "xkb: ignoring XKB_CONFIG_ROOT {} (bundle database is the contract)",
                        ignored.display()
                    );
                }
                apply_xkb_root(&choice.root);
                return;
            }
            Err(fault) => tracing::error!("xkb: keymap database {fault:?}"),
        }
        XKB_ROOT_READY.store(false, std::sync::atomic::Ordering::Release);
    });
    ensure_xkb_locale_root();
}

/// Weston clients load a compose table for the process locale. iOS uses "C"
/// and has no system X11 locale directory. Point libxkbcommon at the bundled
/// UTF-8 Compose table when `compose.dir` is present.
fn ensure_xkb_locale_root() {
    use std::path::PathBuf;
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("XLOCALEDIR").is_some() {
            return;
        }
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(xkb) = std::env::var_os("XKB_CONFIG_ROOT") {
            candidates.push(PathBuf::from(xkb).join("../locale"));
        }
        if let Ok(share) = std::env::var("WAWONA_SHARE_ROOT") {
            if !share.is_empty() {
                candidates.push(PathBuf::from(share).join("X11/locale"));
            }
        }
        if let Ok(app) = std::env::var("WAWONA_APP_BUNDLE_ROOT") {
            if !app.is_empty() {
                let root = PathBuf::from(app);
                candidates.push(root.join("share/X11/locale"));
                candidates.push(root.join("Contents/Resources/share/X11/locale"));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let exe_str = exe.to_string_lossy();
                if let Some(idx) = exe_str.find(".app/") {
                    let app = PathBuf::from(&exe_str[..idx + 4]);
                    candidates.push(app.join("share/X11/locale"));
                }
                candidates.push(dir.join("../Resources/share/X11/locale"));
                candidates.push(dir.join("share/X11/locale"));
            }
        }
        for candidate in candidates {
            if candidate.join("compose.dir").is_file() {
                if let Ok(canonical) = candidate.canonicalize() {
                    std::env::set_var("XLOCALEDIR", &canonical);
                    tracing::info!("xkb: using bundled compose locale {}", canonical.display());
                    return;
                }
            }
        }
    });
}

/// Nested weston/niri still compile RMLVO from [`ensure_xkb_data_root`].
/// Wawona's own seat keymap is [`crate::core::input::host_keymap::generate_from_host`],
/// not an `XKB_DEFAULT_*` OnceLock. Android `nativeSetXkbDefaults` is unused
/// for the Wawona seat in phase 1.

/// Re-export so callers don't need to depend on the smithay path directly.
pub mod xkb_config_reexport {
    pub use smithay::input::keyboard::XkbConfig;
}

/// Create a temporary file containing the keymap string
pub fn create_keymap_file(content: &str) -> Result<std::fs::File, ()> {
    use std::io::Write;

    let mut file = tempfile::tempfile().map_err(|_| ())?;
    file.write_all(content.as_bytes()).map_err(|_| ())?;
    file.flush().map_err(|_| ())?;

    Ok(file)
}

pub const MINIMAL_KEYMAP: &str = concat!(
    "xkb_keymap {\n",
    "  xkb_keycodes \"minimal\" {\n",
    "    minimum = 8;\n",
    "    maximum = 255;\n",
    "    <ESC>  = 9;\n",
    "    <AE01> = 10;\n",
    "    <AE02> = 11;\n",
    "    <AE03> = 12;\n",
    "    <AE04> = 13;\n",
    "    <AE05> = 14;\n",
    "    <AE06> = 15;\n",
    "    <AE07> = 16;\n",
    "    <AE08> = 17;\n",
    "    <AE09> = 18;\n",
    "    <AE10> = 19;\n",
    "    <AE11> = 20;\n",
    "    <AE12> = 21;\n",
    "    <BKSP> = 22;\n",
    "    <TAB>  = 23;\n",
    "    <AD01> = 24;\n",
    "    <AD02> = 25;\n",
    "    <AD03> = 26;\n",
    "    <AD04> = 27;\n",
    "    <AD05> = 28;\n",
    "    <AD06> = 29;\n",
    "    <AD07> = 30;\n",
    "    <AD08> = 31;\n",
    "    <AD09> = 32;\n",
    "    <AD10> = 33;\n",
    "    <AD11> = 34;\n",
    "    <AD12> = 35;\n",
    "    <RTRN> = 36;\n",
    "    <LCTL> = 37;\n",
    "    <AC01> = 38;\n",
    "    <AC02> = 39;\n",
    "    <AC03> = 40;\n",
    "    <AC04> = 41;\n",
    "    <AC05> = 42;\n",
    "    <AC06> = 43;\n",
    "    <AC07> = 44;\n",
    "    <AC08> = 45;\n",
    "    <AC09> = 46;\n",
    "    <AC10> = 47;\n",
    "    <AC11> = 48;\n",
    "    <TLDE> = 49;\n",
    "    <LFSH> = 50;\n",
    "    <BKSL> = 51;\n",
    "    <AB01> = 52;\n",
    "    <AB02> = 53;\n",
    "    <AB03> = 54;\n",
    "    <AB04> = 55;\n",
    "    <AB05> = 56;\n",
    "    <AB06> = 57;\n",
    "    <AB07> = 58;\n",
    "    <AB08> = 59;\n",
    "    <AB09> = 60;\n",
    "    <AB10> = 61;\n",
    "    <RTSH> = 62;\n",
    "    <LALT> = 64;\n",
    "    <SPCE> = 65;\n",
    "    <HOME> = 110;\n",
    "    <UP>   = 111;\n",
    "    <PGUP> = 112;\n",
    "    <LEFT> = 113;\n",
    "    <RGHT> = 114;\n",
    "    <END>  = 115;\n",
    "    <DOWN> = 116;\n",
    "    <PGDN> = 117;\n",
    "    <LWIN> = 133;\n",
    "  };\n",
    "  xkb_types \"minimal\" {\n",
    "    type \"ONE_LEVEL\" {\n",
    "      modifiers = none;\n",
    "      map[none] = Level1;\n",
    "      level_name[Level1] = \"Any\";\n",
    "    };\n",
    "    type \"TWO_LEVEL\" {\n",
    "      modifiers = Shift;\n",
    "      map[Shift] = Level2;\n",
    "      level_name[Level1] = \"Base\";\n",
    "      level_name[Level2] = \"Shift\";\n",
    "    };\n",
    "  };\n",
    "  xkb_compatibility \"minimal\" {\n",
    "    interpret Any + AnyOf(all) { action = SetMods(modifiers=modMapMods,clearLocks); };\n",
    "  };\n",
    "  xkb_symbols \"minimal\" {\n",
    "    key <ESC>  { [ Escape ] };\n",
    "    key <AE01> { [ 1, exclam ] };\n",
    "    key <AE02> { [ 2, at ] };\n",
    "    key <AE03> { [ 3, numbersign ] };\n",
    "    key <AE04> { [ 4, dollar ] };\n",
    "    key <AE05> { [ 5, percent ] };\n",
    "    key <AE06> { [ 6, asciicircum ] };\n",
    "    key <AE07> { [ 7, ampersand ] };\n",
    "    key <AE08> { [ 8, asterisk ] };\n",
    "    key <AE09> { [ 9, parenleft ] };\n",
    "    key <AE10> { [ 0, parenright ] };\n",
    "    key <AE11> { [ minus, underscore ] };\n",
    "    key <AE12> { [ equal, plus ] };\n",
    "    key <BKSP> { [ BackSpace ] };\n",
    "    key <TAB>  { [ Tab, ISO_Left_Tab ] };\n",
    "    key <AD01> { [ q, Q ] };\n",
    "    key <AD02> { [ w, W ] };\n",
    "    key <AD03> { [ e, E ] };\n",
    "    key <AD04> { [ r, R ] };\n",
    "    key <AD05> { [ t, T ] };\n",
    "    key <AD06> { [ y, Y ] };\n",
    "    key <AD07> { [ u, U ] };\n",
    "    key <AD08> { [ i, I ] };\n",
    "    key <AD09> { [ o, O ] };\n",
    "    key <AD10> { [ p, P ] };\n",
    "    key <AD11> { [ bracketleft, braceleft ] };\n",
    "    key <AD12> { [ bracketright, braceright ] };\n",
    "    key <RTRN> { [ Return ] };\n",
    "    key <LCTL> { [ Control_L ] };\n",
    "    key <AC01> { [ a, A ] };\n",
    "    key <AC02> { [ s, S ] };\n",
    "    key <AC03> { [ d, D ] };\n",
    "    key <AC04> { [ f, F ] };\n",
    "    key <AC05> { [ g, G ] };\n",
    "    key <AC06> { [ h, H ] };\n",
    "    key <AC07> { [ j, J ] };\n",
    "    key <AC08> { [ k, K ] };\n",
    "    key <AC09> { [ l, L ] };\n",
    "    key <AC10> { [ semicolon, colon ] };\n",
    "    key <AC11> { [ apostrophe, quotedbl ] };\n",
    "    key <TLDE> { [ grave, asciitilde ] };\n",
    "    key <LFSH> { [ Shift_L ] };\n",
    "    key <BKSL> { [ backslash, bar ] };\n",
    "    key <AB01> { [ z, Z ] };\n",
    "    key <AB02> { [ x, X ] };\n",
    "    key <AB03> { [ c, C ] };\n",
    "    key <AB04> { [ v, V ] };\n",
    "    key <AB05> { [ b, B ] };\n",
    "    key <AB06> { [ n, N ] };\n",
    "    key <AB07> { [ m, M ] };\n",
    "    key <AB08> { [ comma, less ] };\n",
    "    key <AB09> { [ period, greater ] };\n",
    "    key <AB10> { [ slash, question ] };\n",
    "    key <RTSH> { [ Shift_R ] };\n",
    "    key <LALT> { [ Alt_L, Meta_L ] };\n",
    "    key <SPCE> { [ space ] };\n",
    "    key <HOME> { [ Home ] };\n",
    "    key <UP>   { [ Up ] };\n",
    "    key <PGUP> { [ Prior ] };\n",
    "    key <LEFT> { [ Left ] };\n",
    "    key <RGHT> { [ Right ] };\n",
    "    key <END>  { [ End ] };\n",
    "    key <DOWN> { [ Down ] };\n",
    "    key <PGDN> { [ Next ] };\n",
    "    key <LWIN> { [ Super_L ] };\n",
    "    modifier_map Shift { <LFSH>, <RTSH> };\n",
    "    modifier_map Control { <LCTL> };\n",
    "    modifier_map Mod1 { <LALT> };\n",
    "    modifier_map Mod4 { <LWIN> };\n",
    "  };\n",
    "};\n"
);

#[cfg(test)]
mod xkb_root_tests {
    use super::{
        XkbDatabaseFault, bundle_xkb_dir, choose_xkb_database, classify_xkb_database,
        compile_bundled_keymap, keysym_for_keycode,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    fn tree(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        for sub in ["rules", "symbols", "keycodes", "types"] {
            fs::create_dir_all(dir.join(sub)).unwrap();
        }
        dir
    }

    #[test]
    fn native_xkb_discovery_preserves_explicit_refusal() {
        let native = tempfile::tempdir().unwrap();
        for sub in ["rules", "symbols", "keycodes", "types"] {
            fs::create_dir_all(native.path().join(sub)).unwrap();
        }
        fs::write(native.path().join("rules/evdev"), "! model = pc105\n").unwrap();
        let explicit = tempfile::tempdir().unwrap();
        assert_eq!(super::resolve_non_bundle_xkb_database(None, Some(native.path())),
                   Some(native.path().to_path_buf()));
        assert!(super::resolve_non_bundle_xkb_database(
            Some(explicit.path().as_os_str()), Some(native.path())).is_none());
        assert!(super::resolve_non_bundle_xkb_database(
            Some(std::ffi::OsStr::new("")), Some(native.path())).is_none());
        assert!(super::resolve_non_bundle_xkb_database(None, None).is_none());
        assert_eq!(super::resolve_non_bundle_xkb_database(
            Some(native.path().as_os_str()), None), Some(native.path().to_path_buf()));
    }

    #[test]
    fn missing_database_is_rejected() {
        let dir = std::env::temp_dir().join("wawona-xkb-missing");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(classify_xkb_database(&dir), Err(XkbDatabaseFault::Missing));
    }

    #[test]
    fn incomplete_database_is_rejected() {
        let dir = std::env::temp_dir().join("wawona-xkb-incomplete");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("rules")).unwrap();
        fs::write(dir.join("rules/evdev"), "! model = pc\n").unwrap();
        assert_eq!(classify_xkb_database(&dir), Err(XkbDatabaseFault::Incomplete));
    }

    #[test]
    fn malformed_rules_are_rejected() {
        let dir = tree("wawona-xkb-malformed");
        fs::write(dir.join("rules/evdev"), "this is not a rules file\n").unwrap();
        assert_eq!(classify_xkb_database(&dir), Err(XkbDatabaseFault::Malformed));
    }

    #[test]
    fn valid_database_is_accepted() {
        let dir = tree("wawona-xkb-valid");
        fs::write(dir.join("rules/evdev"), "! model = pc105\n").unwrap();
        assert_eq!(classify_xkb_database(&dir), Ok(()));
    }

    fn ports_db() -> PathBuf {
        let path = PathBuf::from("/tmp/ports-xkb-1.13.2/share/X11/xkb");
        assert!(path.join("rules/evdev").is_file(), "ports xkb database missing");
        path
    }

    fn copy_db(name: &str) -> PathBuf {
        let dest = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dest);
        std::process::Command::new("/bin/cp")
            .args(["-RL", ports_db().to_str().unwrap(), dest.to_str().unwrap()])
            .status()
            .unwrap();
        dest
    }

    #[test]
    fn layouts_differ_by_keysym_not_only_by_hash() {
        let db = ports_db();
        let us = compile_bundled_keymap(&db, "us", "").unwrap();
        let de = compile_bundled_keymap(&db, "de", "").unwrap();
        let fr = compile_bundled_keymap(&db, "fr", "").unwrap();
        let dvorak = compile_bundled_keymap(&db, "us", "dvorak").unwrap();
        let ad01 = 24u32;
        let us_ad01 = keysym_for_keycode(&us, ad01).unwrap();
        let de_ad01 = keysym_for_keycode(&de, ad01).unwrap();
        let fr_ad01 = keysym_for_keycode(&fr, ad01).unwrap();
        let dvorak_ad01 = keysym_for_keycode(&dvorak, ad01).unwrap();
        assert_eq!(us_ad01, 0x71, "us AD01 is q");
        assert_eq!(de_ad01, 0x71, "de AD01 is q");
        assert_eq!(fr_ad01, 0x61, "fr AD01 is a");
        assert_ne!(dvorak_ad01, us_ad01, "us(dvorak) changes AD01");
        let ae11 = 20u32;
        assert_ne!(
            keysym_for_keycode(&us, ae11).unwrap(),
            keysym_for_keycode(&de, ae11).unwrap(),
            "us and de differ on AE11"
        );
        assert!(!us.contains("xkb_keycodes \"minimal\""));
    }

    #[test]
    fn missing_or_malformed_database_does_not_compile() {
        let missing = std::env::temp_dir().join("wawona-xkb-compile-missing");
        let _ = fs::remove_dir_all(&missing);
        fs::create_dir_all(&missing).unwrap();
        assert_eq!(compile_bundled_keymap(&missing, "us", ""), Err(XkbDatabaseFault::Missing));
        let bad = copy_db("wawona-xkb-compile-bad");
        fs::write(bad.join("rules/evdev"), "not rules\n").unwrap();
        assert_eq!(compile_bundled_keymap(&bad, "us", ""), Err(XkbDatabaseFault::Malformed));
        let nosym = copy_db("wawona-xkb-compile-nosym");
        fs::remove_file(nosym.join("symbols/us")).unwrap();
        assert!(compile_bundled_keymap(&nosym, "us", "").is_err());
    }

    #[test]
    fn mutating_a_symbol_changes_the_compiled_keysym() {
        let db = copy_db("wawona-xkb-compile-mutate");
        let before = compile_bundled_keymap(&db, "us", "").unwrap();
        let path = db.join("symbols/us");
        let text = fs::read_to_string(&path).unwrap();
        let needle = "key <AD01>\t{[	 q,	 Q		]};";
        assert!(text.contains(needle), "expected basic us AD01 line");
        fs::write(&path, text.replacen(needle, "key <AD01>\t{[	 w,	 Q		]};", 1)).unwrap();
        let after = compile_bundled_keymap(&db, "us", "").unwrap();
        assert_eq!(keysym_for_keycode(&before, 24).unwrap(), 0x71);
        assert_eq!(keysym_for_keycode(&after, 24).unwrap(), 0x77);
    }

    #[test]
    fn bundle_path_is_resources_xkb_not_a_parent_checkout() {
        let exe = Path::new("/tmp/relocated app/Wawona.app/Contents/MacOS/Wawona");
        let dir = bundle_xkb_dir(exe).unwrap();
        assert_eq!(dir, Path::new("/tmp/relocated app/Wawona.app/Contents/Resources/xkb"));
        assert!(bundle_xkb_dir(Path::new("/opt/checkout/target/debug/wawona")).is_none());
    }

    #[test]
    fn stale_environment_override_does_not_replace_the_bundle() {
        let dir = tree("wawona-xkb-override");
        fs::write(dir.join("rules/evdev"), "! model = pc105\n").unwrap();
        let stale = Path::new("/tmp/stale-xkb");
        let choice = choose_xkb_database(Some(&dir), Some(stale)).unwrap();
        assert_eq!(choice.root, dir);
        assert_eq!(choice.ignored_override.as_deref(), Some(stale));
    }
}
