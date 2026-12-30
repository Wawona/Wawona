//! OLE drop target. A native Windows drag becomes a Wayland server drop.
//!
//! Only COPY is returned, and only when the source offered COPY. MOVE stays
//! disabled until a cross-protocol completion acknowledgement exists. Format
//! checks use `QueryGetData` and do not read the payload. The payload is read
//! on drop through a marshaled data object with a bounded wait. File contents
//! are never opened. Production logs keep kind, byte count, and surface id.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{implement, Interface, Ref};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::Marshal::CoMarshalInterThreadInterfaceInStream;
use windows::Win32::System::Com::StructuredStorage::CoGetInterfaceAndReleaseStream;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, IDataObject, IStream, COINIT_MULTITHREADED, DVASPECT_CONTENT,
    FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop, CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;

use crate::input::{self, HostInput};

const MAX_DROP_BYTES: usize = 1024 * 1024;
const MAX_DROP_FILES: usize = 64;
const MAX_PATH_UNITS: usize = 32_768;
const GETDATA_TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_GETDATA_WORKERS: usize = 2;

static TARGETS: OnceLock<Mutex<HashMap<isize, u64>>> = OnceLock::new();
static ACTIVE: Mutex<Option<ActiveDrag>> = Mutex::new(None);
static GETDATA_WORKERS: AtomicUsize = AtomicUsize::new(0);
static CORE: OnceLock<Arc<wawona::WawonaCore>> = OnceLock::new();
const ACCEPT_WAIT: Duration = Duration::from_millis(800);

#[derive(Clone, Copy, PartialEq, Eq)]
enum OfferKind {
    Text,
    UriList,
}

struct ActiveDrag {
    hwnd: isize,
    surface: u64,
    kind: OfferKind,
}

pub fn bind_core(core: std::sync::Arc<wawona::WawonaCore>) {
    let _ = CORE.set(core);
    // SAFETY: OLE is initialized once on the window thread before any drop target.
    unsafe {
        let _ = OleInitialize(None);
    }
}

pub fn register(hwnd: HWND, surface: u64) {
    let target: IDropTarget = TextDrop { hwnd, surface }.into();
    // SAFETY: hwnd belongs to this process and the target stays alive in the OLE registration.
    let registered = unsafe { RegisterDragDrop(hwnd, &target) };
    if registered.is_err() {
        eprintln!("[wawona-windows-host] dnd register failed surface={surface}");
        return;
    }
    if let Ok(mut map) = targets().lock() {
        map.insert(hwnd.0 as isize, surface);
    }
}

pub fn revoke(hwnd: HWND) {
    let surface = targets()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&(hwnd.0 as isize)));
    // SAFETY: hwnd was registered on this thread. A failed registration is ignored.
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
    if let Some(surface) = surface {
        leave_if_active(hwnd, surface);
    }
}

fn targets() -> &'static Mutex<HashMap<isize, u64>> {
    TARGETS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[implement(IDropTarget)]
struct TextDrop {
    hwnd: HWND,
    surface: u64,
}

impl IDropTarget_Impl for TextDrop_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        leave_other(self.hwnd, self.surface);
        let offered = allowed_effect(effect);
        let kind = data.as_ref().and_then(query_kind);
        let point = client_point(self.hwnd, pt);
        let accepted = kind.is_some() && offered.contains(DROPEFFECT_COPY) && point.is_some();
        set_copy(effect, accepted);
        if let (true, Some(kind), Some((x, y))) = (accepted, kind, point) {
            if !emit(HostInput::DragEnter {
                surface: self.surface,
                x,
                y,
                mimes: mime_list(kind).into(),
                copy: true,
            }) || !emit(HostInput::DragMotion {
                surface: self.surface,
                x,
                y,
            }) {
                set_copy(effect, false);
                eprintln!(
                    "[wawona-windows-host] dnd reject surface={} reason=queue",
                    self.surface
                );
                return Ok(());
            }
            if let Ok(mut active) = ACTIVE.lock() {
                *active = Some(ActiveDrag {
                    hwnd: self.hwnd.0 as isize,
                    surface: self.surface,
                    kind,
                });
            }
            crate::desktop::flush_drag_queue();
            eprintln!(
                "[wawona-windows-host] dnd enter surface={} kind={} copy=1",
                self.surface,
                kind_label(kind)
            );
        } else {
            eprintln!(
                "[wawona-windows-host] dnd reject surface={} reason={}",
                self.surface,
                reject_reason(kind, offered, point)
            );
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let offered = allowed_effect(effect);
        let active = active_for(self.hwnd, self.surface);
        let point = client_point(self.hwnd, pt);
        let accepted = active.is_some() && offered.contains(DROPEFFECT_COPY) && point.is_some();
        set_copy(effect, accepted);
        if !accepted {
            if active.is_some() {
                leave_if_active(self.hwnd, self.surface);
            }
            return Ok(());
        }
        if let Some((x, y)) = point {
            if !emit(HostInput::DragMotion {
                surface: self.surface,
                x,
                y,
            }) {
                set_copy(effect, false);
                leave_if_active(self.hwnd, self.surface);
                return Ok(());
            }
        }
        crate::desktop::flush_drag_queue();
        if accept_state() == 2 {
            set_copy(effect, false);
            leave_if_active(self.hwnd, self.surface);
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        leave_if_active(self.hwnd, self.surface);
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let offered = allowed_effect(effect);
        let Some(active) = active_for(self.hwnd, self.surface) else {
            set_copy(effect, false);
            return Ok(());
        };
        let point = client_point(self.hwnd, pt);
        if !offered.contains(DROPEFFECT_COPY) || point.is_none() {
            set_copy(effect, false);
            leave_if_active(self.hwnd, self.surface);
            return Ok(());
        }
        crate::desktop::flush_drag_queue();
        if !wait_for_copy_accept() {
            set_copy(effect, false);
            leave_if_active(self.hwnd, self.surface);
            eprintln!(
                "[wawona-windows-host] dnd reject surface={} reason=rejected",
                self.surface
            );
            return Ok(());
        }
        let payload = data
            .as_ref()
            .and_then(|data| read_payload_bounded(data, active.kind));
        match (payload, point) {
            (Some(payload), Some((x, y))) => {
                let queued = emit(HostInput::DragMotion {
                    surface: self.surface,
                    x,
                    y,
                }) && emit(HostInput::DragDrop {
                    surface: self.surface,
                    x,
                    y,
                    data: payload.clone(),
                });
                if !queued {
                    set_copy(effect, false);
                    leave_if_active(self.hwnd, self.surface);
                    eprintln!(
                        "[wawona-windows-host] dnd reject surface={} reason=queue",
                        self.surface
                    );
                    return Ok(());
                }
                crate::desktop::flush_drag_queue();
                if !crate::desktop::last_drop_ok() {
                    set_copy(effect, false);
                    leave_if_active(self.hwnd, self.surface);
                    eprintln!(
                        "[wawona-windows-host] dnd reject surface={} reason=rejected",
                        self.surface
                    );
                    return Ok(());
                }
                set_copy(effect, true);
                eprintln!(
                    "[wawona-windows-host] dnd drop surface={} kind={} bytes={}",
                    self.surface,
                    kind_label(active.kind),
                    payload.len()
                );
                clear_active(self.hwnd, self.surface);
            }
            _ => {
                set_copy(effect, false);
                leave_if_active(self.hwnd, self.surface);
            }
        }
        Ok(())
    }
}

fn accept_state() -> u8 {
    CORE.get().map(|core| core.dnd_accept_state()).unwrap_or(2)
}

fn wait_for_copy_accept() -> bool {
    let started = Instant::now();
    loop {
        if let Some(core) = CORE.get() {
            let _ = core.dispatch_events(8);
        }
        crate::desktop::flush_drag_queue();
        match accept_state() {
            1 => return true,
            2 => return false,
            _ => {
                if started.elapsed() >= ACCEPT_WAIT {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

fn emit(event: HostInput) -> bool {
    let Some(queue) = crate::desktop::input_queue() else {
        return false;
    };
    input::push(&queue, event)
}

fn active_for(hwnd: HWND, surface: u64) -> Option<ActiveDrag> {
    let active = ACTIVE.lock().ok()?;
    active.as_ref().and_then(|drag| {
        (drag.hwnd == hwnd.0 as isize && drag.surface == surface).then_some(ActiveDrag {
            hwnd: drag.hwnd,
            surface: drag.surface,
            kind: drag.kind,
        })
    })
}

fn clear_active(hwnd: HWND, surface: u64) {
    if let Ok(mut active) = ACTIVE.lock() {
        if active
            .as_ref()
            .is_some_and(|drag| drag.hwnd == hwnd.0 as isize && drag.surface == surface)
        {
            *active = None;
        }
    }
}

fn leave_if_active(hwnd: HWND, surface: u64) {
    let was_active = active_for(hwnd, surface).is_some();
    clear_active(hwnd, surface);
    if was_active {
        let _ = emit(HostInput::DragLeave { surface });
        eprintln!("[wawona-windows-host] dnd leave surface={surface}");
    }
}

fn leave_other(hwnd: HWND, surface: u64) {
    let previous = ACTIVE.lock().ok().and_then(|active| {
        active.as_ref().and_then(|drag| {
            (drag.hwnd != hwnd.0 as isize || drag.surface != surface)
                .then_some((drag.hwnd, drag.surface))
        })
    });
    if let Some((prev_hwnd, prev_surface)) = previous {
        leave_if_active(HWND(prev_hwnd as *mut _), prev_surface);
    }
}

fn kind_label(kind: OfferKind) -> &'static str {
    match kind {
        OfferKind::Text => "text",
        OfferKind::UriList => "uri-list",
    }
}

fn mime_list(kind: OfferKind) -> &'static str {
    match kind {
        OfferKind::Text => "text/plain;charset=utf-8,text/plain",
        OfferKind::UriList => "text/uri-list",
    }
}

fn reject_reason(
    kind: Option<OfferKind>,
    offered: DROPEFFECT,
    point: Option<(i32, i32)>,
) -> &'static str {
    if kind.is_none() {
        "unsupported"
    } else if !offered.contains(DROPEFFECT_COPY) {
        "move-only"
    } else if point.is_none() {
        "coordinate"
    } else {
        "rejected"
    }
}

fn allowed_effect(effect: *mut DROPEFFECT) -> DROPEFFECT {
    if effect.is_null() {
        return DROPEFFECT_NONE;
    }
    // SAFETY: OLE passes a readable DROPEFFECT for this callback.
    unsafe { *effect }
}

fn set_copy(effect: *mut DROPEFFECT, accepted: bool) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes a writable DROPEFFECT for this callback.
    unsafe {
        *effect = if accepted {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        };
    }
}

fn client_point(hwnd: HWND, pt: &POINTL) -> Option<(i32, i32)> {
    let mut point = windows::Win32::Foundation::POINT { x: pt.x, y: pt.y };
    // SAFETY: hwnd belongs to this process.
    let ok = unsafe { ScreenToClient(hwnd, &mut point) };
    if !ok.as_bool() {
        return None;
    }
    crate::desktop::drop_point(hwnd, point.x, point.y)
}

fn query_kind(data: &IDataObject) -> Option<OfferKind> {
    if query_format(data, CF_HDROP.0) {
        Some(OfferKind::UriList)
    } else if query_format(data, CF_UNICODETEXT.0) {
        Some(OfferKind::Text)
    } else {
        None
    }
}

fn query_format(data: &IDataObject, format: u16) -> bool {
    let format = format_etc(format);
    // SAFETY: QueryGetData does not return an owned medium.
    unsafe { data.QueryGetData(&format).is_ok() }
}

fn format_etc(format: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: format,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn read_payload_bounded(data: &IDataObject, kind: OfferKind) -> Option<String> {
    if !reserve_getdata_worker() {
        return None;
    }
    // SAFETY: the data object is marshaled so GetData does not run unbounded on the STA.
    let stream = match unsafe { CoMarshalInterThreadInterfaceInStream(&IDataObject::IID, data) } {
        Ok(stream) => stream,
        Err(_) => {
            GETDATA_WORKERS.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
    };
    let (tx, rx) = mpsc::channel();
    let stream = SendStream(Some(stream));
    let spawned = std::thread::Builder::new()
        .name("wwn-dnd-getdata".into())
        .spawn(move || {
            let mut stream = stream;
            let result = stream
                .take()
                .and_then(|stream| read_marshaled(stream, kind));
            GETDATA_WORKERS.fetch_sub(1, Ordering::SeqCst);
            let _ = tx.send(result);
        });
    if spawned.is_err() {
        GETDATA_WORKERS.fetch_sub(1, Ordering::SeqCst);
        return None;
    }
    rx.recv_timeout(GETDATA_TIMEOUT).ok().flatten()
}

struct SendStream(Option<IStream>);
// SAFETY: the stream holds a marshaled interface intended for another thread.
unsafe impl Send for SendStream {}

impl SendStream {
    fn take(&mut self) -> Option<IStream> {
        self.0.take()
    }
}

impl Drop for SendStream {
    fn drop(&mut self) {
        if let Some(stream) = self.0.take() {
            // SAFETY: an unreleased marshaled stream must be released exactly once.
            unsafe {
                let released: windows::core::Result<IDataObject> =
                    CoGetInterfaceAndReleaseStream(&stream);
                drop(released);
            }
        }
    }
}

fn read_marshaled(stream: IStream, kind: OfferKind) -> Option<String> {
    // SAFETY: this worker owns the marshaled stream and initializes COM for the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let data: windows::core::Result<IDataObject> = CoGetInterfaceAndReleaseStream(&stream);
        let payload = data.ok().and_then(|data| read_payload(&data, kind));
        CoUninitialize();
        payload
    }
}

fn read_payload(data: &IDataObject, kind: OfferKind) -> Option<String> {
    match kind {
        OfferKind::Text => read_text(data),
        OfferKind::UriList => read_uri_list(data),
    }
}

fn read_text(data: &IDataObject) -> Option<String> {
    let bytes = read_hglobal(data, CF_UNICODETEXT.0)?;
    decode_utf16_hglobal(&bytes)
}

fn read_uri_list(data: &IDataObject) -> Option<String> {
    let bytes = read_hglobal(data, CF_HDROP.0)?;
    uri_list_from_hdrop(&bytes)
}

fn read_hglobal(data: &IDataObject, format: u16) -> Option<Vec<u8>> {
    let format = format_etc(format);
    // SAFETY: GetData returns an owned STGMEDIUM that is released exactly once.
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let bytes = if medium.tymed != TYMED_HGLOBAL.0 as u32 {
            None
        } else {
            let global = medium.u.hGlobal;
            let size = GlobalSize(global);
            if size == 0 || size > MAX_DROP_BYTES {
                None
            } else {
                let ptr = GlobalLock(global) as *const u8;
                if ptr.is_null() {
                    None
                } else {
                    let owned = std::slice::from_raw_parts(ptr, size).to_vec();
                    let _ = GlobalUnlock(global);
                    Some(owned)
                }
            }
        };
        ReleaseStgMedium(&mut medium);
        bytes
    }
}

fn reserve_getdata_worker() -> bool {
    loop {
        let current = GETDATA_WORKERS.load(Ordering::SeqCst);
        if current >= MAX_GETDATA_WORKERS {
            return false;
        }
        if GETDATA_WORKERS
            .compare_exchange(current, current + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return true;
        }
    }
}

fn decode_utf16_hglobal(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 2 || bytes.len() % 2 != 0 || bytes.len() > MAX_DROP_BYTES {
        return None;
    }
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    let end = units.iter().position(|unit| *unit == 0)?;
    if end == 0 {
        return None;
    }
    String::from_utf16(&units[..end]).ok()
}

fn uri_list_from_hdrop(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 20 || bytes.len() > MAX_DROP_BYTES {
        return None;
    }
    let offset = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let wide = i32::from_le_bytes(bytes[16..20].try_into().ok()?) != 0;
    if !wide || offset < 20 || offset % 2 != 0 || offset >= bytes.len() {
        return None;
    }
    if (bytes.len() - offset) % 2 != 0 {
        return None;
    }
    let units = bytes[offset..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    if units.len() < 2 || units[units.len() - 1] != 0 || units[units.len() - 2] != 0 {
        return None;
    }
    let mut paths = Vec::new();
    let mut start = 0usize;
    while start < units.len() {
        if units[start] == 0 {
            break;
        }
        let end = units[start..]
            .iter()
            .position(|unit| *unit == 0)
            .map(|rel| start + rel)?;
        if end - start > MAX_PATH_UNITS || paths.len() >= MAX_DROP_FILES {
            return None;
        }
        let path = String::from_utf16(&units[start..end]).ok()?;
        paths.push(file_uri(&path)?);
        start = end + 1;
    }
    if paths.is_empty() || start >= units.len() || units[start] != 0 {
        return None;
    }
    let mut list = paths.join("\r\n");
    list.push_str("\r\n");
    (list.len() <= MAX_DROP_BYTES).then_some(list)
}

fn file_uri(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let normalized = path.replace('\\', "/");
    if normalized.starts_with("//")
        || normalized.starts_with("/??/")
        || normalized.contains("/../")
        || normalized.ends_with("/..")
        || normalized.starts_with("../")
        || normalized == ".."
    {
        return None;
    }
    let bytes = normalized.as_bytes();
    let drive_absolute =
        bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    if !drive_absolute {
        return None;
    }
    let mut uri = String::from("file:///");
    for ch in normalized.chars() {
        match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '/' | ':' | '-' | '_' | '.' | '~' => uri.push(ch),
            _ => {
                let mut buf = [0u8; 4];
                for byte in ch.encode_utf8(&mut buf).as_bytes() {
                    uri.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    Some(uri)
}

#[cfg(test)]
mod tests {
    use super::{decode_utf16_hglobal, file_uri, set_copy, uri_list_from_hdrop};
    use windows::Win32::System::Ole::{
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    };

    fn hdrop(path: &str) -> Vec<u8> {
        let units: Vec<u16> = path.encode_utf16().chain([0, 0]).collect();
        let mut bytes = vec![0u8; 20];
        bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1i32.to_le_bytes());
        for unit in units {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn utf16_requires_nul_and_bound() {
        let mut bytes = Vec::new();
        for unit in "drop-α".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
        assert_eq!(decode_utf16_hglobal(&bytes).as_deref(), Some("drop-α"));
        assert!(decode_utf16_hglobal(&[b'a', 0]).is_none());
        assert!(decode_utf16_hglobal(&vec![b'a', 0, b'b', 0]).is_none());
        let preserved = "  keep\nlines  \nfile://literal\nα";
        let mut wide = Vec::new();
        for unit in preserved.encode_utf16() {
            wide.extend_from_slice(&unit.to_le_bytes());
        }
        wide.extend_from_slice(&0u16.to_le_bytes());
        assert_eq!(decode_utf16_hglobal(&wide).as_deref(), Some(preserved));
    }

    #[test]
    fn file_uri_accepts_drive_absolute_and_rejects_unsafe_paths() {
        assert_eq!(
            file_uri(r"C:\tmp\a b.txt").as_deref(),
            Some("file:///C:/tmp/a%20b.txt")
        );
        assert!(file_uri(r"..\secret.txt").is_none());
        assert!(file_uri(r"C:\tmp\..\secret.txt").is_none());
        assert!(file_uri("relative.txt").is_none());
        assert!(file_uri(r"C:foo.txt").is_none());
        assert!(file_uri(r"\\server\share\a.txt").is_none());
        assert!(file_uri(r"\\.\C:\tmp\a.txt").is_none());
        assert!(file_uri(r"\\?\C:\tmp\a.txt").is_none());
    }

    #[test]
    fn hdrop_requires_alignment_and_double_nul() {
        assert_eq!(
            uri_list_from_hdrop(&hdrop(r"C:\tmp\dnd.txt")).as_deref(),
            Some("file:///C:/tmp/dnd.txt\r\n")
        );
        let mut missing_nul = hdrop(r"C:\tmp\dnd.txt");
        missing_nul.truncate(missing_nul.len() - 2);
        assert!(uri_list_from_hdrop(&missing_nul).is_none());
        let mut odd = hdrop(r"C:\tmp\dnd.txt");
        odd[0..4].copy_from_slice(&21u32.to_le_bytes());
        assert!(uri_list_from_hdrop(&odd).is_none());
        assert!(uri_list_from_hdrop(&hdrop(r"C:\tmp\..\dnd.txt")).is_none());
    }

    #[test]
    fn copy_effect_never_returns_move() {
        let mut effect = DROPEFFECT_MOVE;
        set_copy(&mut effect, true);
        assert_eq!(effect, DROPEFFECT_COPY);
        set_copy(&mut effect, false);
        assert_eq!(effect, DROPEFFECT_NONE);
        let mut offered = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0);
        set_copy(&mut offered, offered.contains(DROPEFFECT_COPY));
        assert_eq!(offered, DROPEFFECT_COPY);
    }
}
