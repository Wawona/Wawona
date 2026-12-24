//! OLE drop target. A text drag from another Windows app becomes a Wayland drop.

use std::sync::{Arc, OnceLock};

use windows::core::{implement, Interface, Ref};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium, CF_UNICODETEXT,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::Graphics::Gdi::ScreenToClient;

static CORE: OnceLock<Arc<wawona::WawonaCore>> = OnceLock::new();

pub fn bind_core(core: Arc<wawona::WawonaCore>) {
    let _ = CORE.set(core);
    // SAFETY: OLE is initialized once on the window thread before any drop target.
    unsafe {
        let _ = OleInitialize(None);
    }
}

pub fn register(hwnd: HWND, surface: u64) {
    let target: IDropTarget = TextDrop { hwnd, surface }.into();
    // SAFETY: hwnd belongs to this process and the target stays alive in the OLE registration.
    unsafe {
        let _ = RegisterDragDrop(hwnd, &target);
    }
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
        let accepted = data.as_ref().is_some_and(has_text);
        set_effect(effect, accepted);
        if accepted {
            if let (Some(core), Some((x, y))) = (CORE.get(), client_point(self.hwnd, pt)) {
                core.inject_drag_enter(
                    wawona::WindowId::new(self.surface),
                    f64::from(x),
                    f64::from(y),
                    "text/plain,text/plain;charset=utf-8".into(),
                );
            }
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        set_effect(effect, true);
        if let (Some(core), Some((x, y))) = (CORE.get(), client_point(self.hwnd, pt)) {
            core.inject_drag_motion(
                wawona::WindowId::new(self.surface),
                f64::from(x),
                f64::from(y),
            );
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if let Some(core) = CORE.get() {
            core.inject_drag_leave(wawona::WindowId::new(self.surface));
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let text = data.as_ref().and_then(read_text);
        set_effect(effect, text.is_some());
        if let (Some(core), Some(text), Some((x, y))) =
            (CORE.get(), text, client_point(self.hwnd, pt))
        {
            core.inject_drag_motion(
                wawona::WindowId::new(self.surface),
                f64::from(x),
                f64::from(y),
            );
            core.inject_drag_drop(wawona::WindowId::new(self.surface), text);
        }
        Ok(())
    }
}

fn set_effect(effect: *mut DROPEFFECT, accepted: bool) {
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
    ok.as_bool().then_some((point.x, point.y))
}

fn has_text(data: &IDataObject) -> bool {
    read_text(data).is_some()
}

fn read_text(data: &IDataObject) -> Option<String> {
    let format = FORMATETC {
        cfFormat: CF_UNICODETEXT.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: GetData returns an owned STGMEDIUM that is released below.
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let global = medium.u.hGlobal;
        let ptr = GlobalLock(global) as *const u16;
        let text = if ptr.is_null() {
            None
        } else {
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 1_000_000 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(global);
            Some(text)
        };
        ReleaseStgMedium(&mut medium);
        text
    }
}
