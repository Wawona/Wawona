//! OLE drop target. A native Windows drag becomes a Wayland server drop.
//!
//! Format checks use `QueryGetData` and do not read the payload. The payload is
//! read only on drop, bounded, and queued for the host loop. File contents are
//! never opened. Production logs keep kind, byte count, and surface id.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use windows::core::{implement, Ref};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop, CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE,
    DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;

use crate::input::{self, HostInput};

const MAX_DROP_BYTES: usize = 1024 * 1024;
const MAX_DROP_FILES: usize = 64;
const MAX_PATH_UNITS: usize = 32_768;

static TARGETS: OnceLock<Mutex<HashMap<isize, u64>>> = OnceLock::new();
static ACTIVE: Mutex<Option<ActiveDrag>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Eq)]
enum OfferKind {
    Text,
    UriList,
}

struct ActiveDrag {
    hwnd: isize,
    surface: u64,
    kind: OfferKind,
    copy: bool,
}

pub fn bind_core(_core: std::sync::Arc<wawona::WawonaCore>) {
    // SAFETY: OLE is initialized once on the window thread before any drop target.
    unsafe {
        let _ = OleInitialize(None);
    }
}

pub fn register(hwnd: HWND, surface: u64) {
    targets().lock().ok().map(|mut map| {
        map.insert(hwnd.0 as isize, surface);
    });
    let target: IDropTarget = TextDrop { hwnd, surface }.into();
    // SAFETY: hwnd belongs to this process and the target stays alive in the OLE registration.
    unsafe {
        if RegisterDragDrop(hwnd, &target).is_err() {
            eprintln!("[wawona-windows-host] dnd register failed surface={surface}");
        }
    }
}

pub fn revoke(hwnd: HWND) {
    let surface = targets()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(&(hwnd.0 as isize)));
    // SAFETY: hwnd was registered on this thread.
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
        let copy = offered.contains(DROPEFFECT_COPY);
        let accepted = kind.is_some() && (copy || offered.contains(DROPEFFECT_MOVE));
        set_effect(effect, accepted, copy);
        if let (true, Some(kind), Some((x, y))) = (accepted, kind, client_point(self.hwnd, pt)) {
            if let Ok(mut active) = ACTIVE.lock() {
                *active = Some(ActiveDrag {
                    hwnd: self.hwnd.0 as isize,
                    surface: self.surface,
                    kind,
                    copy,
                });
            }
            let mimes = match kind {
                OfferKind::Text => "text/plain;charset=utf-8,text/plain",
                OfferKind::UriList => "text/uri-list",
            };
            emit(HostInput::DragEnter {
                surface: self.surface,
                x,
                y,
                mimes: mimes.into(),
                copy,
            });
            emit(HostInput::DragMotion {
                surface: self.surface,
                x,
                y,
            });
            eprintln!(
                "[wawona-windows-host] dnd enter surface={} kind={} copy={}",
                self.surface,
                kind_label(kind),
                copy as u8
            );
        } else {
            eprintln!(
                "[wawona-windows-host] dnd reject surface={} reason=unsupported",
                self.surface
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
        let active = active_for(self.hwnd, self.surface);
        set_effect(
            effect,
            active.is_some(),
            active.as_ref().is_some_and(|drag| drag.copy),
        );
        if active.is_some() {
            if let Some((x, y)) = client_point(self.hwnd, pt) {
                emit(HostInput::DragMotion {
                    surface: self.surface,
                    x,
                    y,
                });
            }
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
        let Some(active) = active_for(self.hwnd, self.surface) else {
            set_effect(effect, false, false);
            return Ok(());
        };
        let payload = data
            .as_ref()
            .and_then(|data| read_payload(data, active.kind));
        let point = client_point(self.hwnd, pt);
        match (payload, point) {
            (Some(payload), Some((x, y))) => {
                set_effect(effect, true, active.copy);
                emit(HostInput::DragMotion {
                    surface: self.surface,
                    x,
                    y,
                });
                eprintln!(
                    "[wawona-windows-host] dnd drop surface={} kind={} bytes={}",
                    self.surface,
                    kind_label(active.kind),
                    payload.len()
                );
                emit(HostInput::DragDrop {
                    surface: self.surface,
                    x,
                    y,
                    data: payload,
                });
                clear_active(self.hwnd, self.surface);
            }
            _ => {
                set_effect(effect, false, false);
                leave_if_active(self.hwnd, self.surface);
            }
        }
        Ok(())
    }
}

fn emit(event: HostInput) {
    if let Some(queue) = crate::desktop::input_queue() {
        input::push(&queue, event);
    }
}

fn active_for(hwnd: HWND, surface: u64) -> Option<ActiveDrag> {
    let active = ACTIVE.lock().ok()?;
    active.as_ref().and_then(|drag| {
        (drag.hwnd == hwnd.0 as isize && drag.surface == surface).then_some(ActiveDrag {
            hwnd: drag.hwnd,
            surface: drag.surface,
            kind: drag.kind,
            copy: drag.copy,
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
        emit(HostInput::DragLeave { surface });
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

fn allowed_effect(effect: *mut DROPEFFECT) -> DROPEFFECT {
    if effect.is_null() {
        return DROPEFFECT_NONE;
    }
    // SAFETY: OLE passes a readable DROPEFFECT for this callback.
    unsafe { *effect }
}

fn set_effect(effect: *mut DROPEFFECT, accepted: bool, copy: bool) {
    if effect.is_null() {
        return;
    }
    // SAFETY: OLE passes a writable DROPEFFECT for this callback.
    unsafe {
        *effect = if !accepted {
            DROPEFFECT_NONE
        } else if copy {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_MOVE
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
    // SAFETY: GetData returns an owned STGMEDIUM that is released below.
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let global = medium.u.hGlobal;
        let size = GlobalSize(global);
        let bytes = if size == 0 || size > MAX_DROP_BYTES {
            None
        } else {
            let ptr = GlobalLock(global) as *const u8;
            if ptr.is_null() {
                None
            } else {
                let slice = std::slice::from_raw_parts(ptr, size);
                let owned = slice.to_vec();
                let _ = GlobalUnlock(global);
                Some(owned)
            }
        };
        ReleaseStgMedium(&mut medium);
        bytes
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
    if bytes.len() < 20 {
        return None;
    }
    let offset = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let wide = i32::from_le_bytes(bytes[16..20].try_into().ok()?) != 0;
    if !wide || offset < 20 || offset >= bytes.len() {
        return None;
    }
    let mut units = bytes[offset..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    if units.is_empty() {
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
        if let Some(uri) = file_uri(&path) {
            paths.push(uri);
        }
        start = end + 1;
    }
    units.clear();
    if paths.is_empty() {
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
    let absolute =
        normalized.starts_with('/') || normalized.as_bytes().get(1).is_some_and(|sep| *sep == b':');
    if !absolute {
        return None;
    }
    let mut uri = String::from("file:///");
    for ch in normalized.trim_start_matches('/').chars() {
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
    use super::{decode_utf16_hglobal, file_uri, uri_list_from_hdrop};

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
    }

    #[test]
    fn file_uri_encodes_and_rejects_relative() {
        assert_eq!(
            file_uri(r"C:\tmp\a b.txt").as_deref(),
            Some("file:///C:/tmp/a%20b.txt")
        );
        assert!(file_uri(r"..\secret.txt").is_none());
        assert!(file_uri("relative.txt").is_none());
    }

    #[test]
    fn hdrop_builds_uri_list_without_reading_files() {
        let path: Vec<u16> = r"C:\tmp\dnd.txt".encode_utf16().chain([0, 0]).collect();
        let mut bytes = vec![0u8; 20];
        bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1i32.to_le_bytes());
        for unit in path {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(
            uri_list_from_hdrop(&bytes).as_deref(),
            Some("file:///C:/tmp/dnd.txt\r\n")
        );
    }
}
