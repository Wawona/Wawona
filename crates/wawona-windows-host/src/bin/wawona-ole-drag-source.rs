//! Native OLE drag source for the Windows host lab. Offers Unicode text, a file
//! drop list, or an unsupported format. The drag starts from a real mouse press.

#[cfg(not(windows))]
fn main() {
    eprintln!("wawona-ole-drag-source runs on Windows.");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(err) = source::run() {
        eprintln!("wawona-ole-drag-source: {err}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod source {
    use std::sync::atomic::{AtomicU32, Ordering};

    use windows::core::{implement, w, BOOL, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{E_NOTIMPL, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Com::{
        IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, DATADIR_GET, DVASPECT_CONTENT,
        FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, CF_HDROP, CF_UNICODETEXT,
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
        RegisterClassW, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, MSG,
        SW_SHOW, WM_DESTROY, WM_LBUTTONDOWN, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    static LAST_EFFECT: AtomicU32 = AtomicU32::new(0);

    pub fn run() -> Result<(), String> {
        // SAFETY: this process owns the OLE apartment and the source window.
        unsafe {
            OleInitialize(None).map_err(|err| err.to_string())?;
            register_class()?;
            let title =
                std::env::var("WWN_OLE_TITLE").unwrap_or_else(|_| "Wawona OLE source".into());
            let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
            let hwnd = CreateWindowExW(
                Default::default(),
                w!("WawonaOleDragSource"),
                PCWSTR(wide.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                280,
                160,
                None,
                None,
                Some(
                    GetModuleHandleW(None)
                        .map_err(|err| err.to_string())?
                        .into(),
                ),
                None,
            )
            .map_err(|err| err.to_string())?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            write_status("ready");
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(())
    }

    unsafe fn register_class() -> Result<(), String> {
        let class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: GetModuleHandleW(None)
                .map_err(|err| err.to_string())?
                .into(),
            lpszClassName: w!("WawonaOleDragSource"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err("register class failed".into());
        }
        Ok(())
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_LBUTTONDOWN => {
                if let Err(err) = start_drag() {
                    write_status(&format!("drag-error {err}"));
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn start_drag() -> Result<(), String> {
        let format = std::env::var("WWN_OLE_FORMAT").unwrap_or_else(|_| "text".into());
        let effects = match std::env::var("WWN_OLE_EFFECTS").as_deref() {
            Ok("move") => DROPEFFECT_MOVE,
            Ok("copy") => DROPEFFECT_COPY,
            _ => DROPEFFECT_COPY | DROPEFFECT_MOVE,
        };
        let data: IDataObject = Offer { format }.into();
        let source: IDropSource = DragSource.into();
        let mut effect = DROPEFFECT(0);
        write_status("dragging");
        // SAFETY: DoDragDrop runs on the source window thread with a live data object.
        let hr = unsafe { DoDragDrop(&data, &source, effects, &mut effect) };
        LAST_EFFECT.store(effect.0, Ordering::SeqCst);
        write_status(&format!("done hr={hr:?} effect={}", effect.0));
        Ok(())
    }

    fn write_status(line: &str) {
        eprintln!("ole-source: {line}");
        let Some(dir) = std::env::var_os("WWN_OLE_STATUS") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("status"), format!("{line}\n"));
    }

    #[implement(IDropSource)]
    struct DragSource;

    impl IDropSource_Impl for DragSource_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if escape.as_bool() {
                return windows::Win32::Foundation::DRAGDROP_S_CANCEL;
            }
            if !keys.contains(MK_LBUTTON) {
                return windows::Win32::Foundation::DRAGDROP_S_DROP;
            }
            HRESULT(0)
        }

        fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
            windows::Win32::Foundation::DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    #[implement(IDataObject)]
    struct Offer {
        format: String,
    }

    impl IDataObject_Impl for Offer_Impl {
        fn GetData(&self, format: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
            let requested =
                unsafe { format.as_ref() }.ok_or(windows::core::Error::from(E_NOTIMPL))?;
            match self.format.as_str() {
                "text" if requested.cfFormat == CF_UNICODETEXT.0 => {
                    let text = if let Ok(path) = std::env::var("WWN_OLE_TEXT_FILE") {
                        std::fs::read_to_string(path).unwrap_or_default()
                    } else {
                        std::env::var("WWN_OLE_TEXT").unwrap_or_else(|_| "w256-dnd".into())
                    };
                    medium_from_utf16(&text)
                }
                "oversize" if requested.cfFormat == CF_UNICODETEXT.0 => {
                    medium_from_utf16(&"x".repeat(1024 * 1024 + 8))
                }
                "hdrop" if requested.cfFormat == CF_HDROP.0 => {
                    let path = std::env::var("WWN_OLE_FILE").unwrap_or_default();
                    medium_from_hdrop(&path)
                }
                "bad-hdrop" if requested.cfFormat == CF_HDROP.0 => medium_from_bytes(&[0u8; 8]),
                _ => Err(windows::core::Error::from(
                    windows::Win32::Foundation::DV_E_FORMATETC,
                )),
            }
        }

        fn GetDataHere(
            &self,
            _format: *const FORMATETC,
            _medium: *mut STGMEDIUM,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
            let Some(requested) = (unsafe { format.as_ref() }) else {
                return windows::Win32::Foundation::DV_E_FORMATETC;
            };
            let ok = match self.format.as_str() {
                "text" | "oversize" => requested.cfFormat == CF_UNICODETEXT.0,
                "hdrop" | "bad-hdrop" => requested.cfFormat == CF_HDROP.0,
                _ => false,
            };
            if ok {
                HRESULT(0)
            } else {
                windows::Win32::Foundation::DV_E_FORMATETC
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            _input: *const FORMATETC,
            output: *mut FORMATETC,
        ) -> HRESULT {
            if !output.is_null() {
                unsafe {
                    (*output).ptd = std::ptr::null_mut();
                }
            }
            windows::Win32::Foundation::DATA_S_SAMEFORMATETC
        }

        fn SetData(
            &self,
            _format: *const FORMATETC,
            _medium: *const STGMEDIUM,
            _release: BOOL,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumFormatEtc(&self, _direction: u32) -> windows::core::Result<IEnumFORMATETC> {
            let _ = DATADIR_GET;
            Err(E_NOTIMPL.into())
        }

        fn DAdvise(
            &self,
            _format: *const FORMATETC,
            _advf: u32,
            _sink: windows::core::Ref<'_, IAdviseSink>,
        ) -> windows::core::Result<u32> {
            Err(windows::Win32::Foundation::OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn DUnadvise(&self, _connection: u32) -> windows::core::Result<()> {
            Err(windows::Win32::Foundation::OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn EnumDAdvise(&self) -> windows::core::Result<windows::Win32::System::Com::IEnumSTATDATA> {
            Err(windows::Win32::Foundation::OLE_E_ADVISENOTSUPPORTED.into())
        }
    }

    fn medium_from_utf16(text: &str) -> windows::core::Result<STGMEDIUM> {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.push(0);
        let bytes = units.len() * 2;
        medium_from_bytes(unsafe { std::slice::from_raw_parts(units.as_ptr() as *const u8, bytes) })
    }

    fn medium_from_hdrop(path: &str) -> windows::core::Result<STGMEDIUM> {
        let mut bytes = vec![0u8; 20];
        bytes[0..4].copy_from_slice(&20u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1i32.to_le_bytes());
        for unit in path.encode_utf16().chain([0, 0]) {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        medium_from_bytes(&bytes)
    }

    fn medium_from_bytes(bytes: &[u8]) -> windows::core::Result<STGMEDIUM> {
        // SAFETY: the HGLOBAL is owned by the returned STGMEDIUM.
        unsafe {
            let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let ptr = GlobalLock(global) as *mut u8;
            if ptr.is_null() {
                return Err(windows::core::Error::from(
                    windows::Win32::Foundation::E_OUTOFMEMORY,
                ));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
            let _ = GlobalUnlock(global);
            Ok(STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: global },
                pUnkForRelease: std::mem::ManuallyDrop::new(None),
            })
        }
    }

    #[allow(dead_code)]
    fn unused_aspect() {
        let _ = DVASPECT_CONTENT;
        let _ = LAST_EFFECT.load(Ordering::SeqCst);
    }
}
