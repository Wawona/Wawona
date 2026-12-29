//! Per-view authenticated CPU bridge session ABI. The native provider owns a
//! handle and never persists credentials. One worker owns one stream; latest
//! frame wins, and dropping the handle stops and joins the worker.
use std::{
    ffi::{c_char, CStr},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
};
use wawona_bridge::read_only_viewer::{self, CpuFrame, PointerControl, ViewerError};

const CONNECTING: u32 = 0;
const AUTHENTICATED: u32 = 1;
const STREAMING: u32 = 2;
const CLOSED: u32 = 3;
const AUTH_FAILED: u32 = 4;
const INVALID_FRAME: u32 = 5;
const UNAVAILABLE: u32 = 6;
const INVALID_ENDPOINT: u32 = 7;

struct Shared {
    stop: AtomicBool,
    status: AtomicU32,
    newest: Mutex<Option<CpuFrame>>,
    pointer: PointerControl,
}
pub struct Viewer {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Viewer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[repr(C)]
pub struct ViewerFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: *mut u8,
    pub size: usize,
    pub capacity: usize,
}
impl From<CpuFrame> for ViewerFrame {
    fn from(frame: CpuFrame) -> Self {
        let mut bytes = std::mem::ManuallyDrop::new(frame.rgba);
        Self {
            width: frame.width,
            height: frame.height,
            pixels: bytes.as_mut_ptr(),
            size: bytes.len(),
            capacity: bytes.capacity(),
        }
    }
}

fn status(error: ViewerError) -> u32 {
    match error {
        ViewerError::InvalidEndpoint | ViewerError::InvalidToken => INVALID_ENDPOINT,
        ViewerError::Unavailable => UNAVAILABLE,
        ViewerError::Authentication => AUTH_FAILED,
        ViewerError::InvalidFrame => INVALID_FRAME,
        ViewerError::Closed => CLOSED,
    }
}

fn start(url: String, session: String, token: String) -> Option<Viewer> {
    let shared = Arc::new(Shared {
        stop: AtomicBool::new(false),
        status: AtomicU32::new(CONNECTING),
        newest: Mutex::new(None),
        pointer: PointerControl::default(),
    });
    let state = Arc::clone(&shared);
    let worker = thread::Builder::new()
        .name("wawona-native-viewer".into())
        .spawn(move || {
            let result = read_only_viewer::receive_with_pointer(
                &url,
                &session,
                &token,
                &state.stop,
                &state.pointer,
                || state.status.store(AUTHENTICATED, Ordering::Release),
                |frame| {
                    let Ok(mut newest) = state.newest.lock() else {
                        return false;
                    };
                    *newest = Some(frame);
                    state.status.store(STREAMING, Ordering::Release);
                    !state.stop.load(Ordering::Acquire)
                },
            );
            // Never allow a disconnected frame to appear live.
            if let Ok(mut newest) = state.newest.lock() {
                *newest = None;
            }
            state
                .status
                .store(result.err().map_or(CLOSED, status), Ordering::Release);
        })
        .ok()?;
    Some(Viewer {
        shared,
        worker: Some(worker),
    })
}

/// # Safety
/// Each pointer must reference a live NUL-terminated UTF-8 string. The
/// returned handle is owned by the caller and freed once; never call after free.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerStart(
    url: *const c_char,
    session: *const c_char,
    token: *const c_char,
) -> *mut Viewer {
    if url.is_null() || session.is_null() || token.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: Valid live C strings are required by this ABI's caller.
    let strings = unsafe {
        [
            CStr::from_ptr(url),
            CStr::from_ptr(session),
            CStr::from_ptr(token),
        ]
    };
    let [url, session, token] = strings;
    let (Ok(url), Ok(session), Ok(token)) = (url.to_str(), session.to_str(), token.to_str()) else {
        return std::ptr::null_mut();
    };
    if url.len() > 512 || session.len() > 64 || token.len() > 256 {
        return std::ptr::null_mut();
    }
    start(url.into(), session.into(), token.into()).map_or(std::ptr::null_mut(), |handle| {
        Box::into_raw(Box::new(handle))
    })
}

/// # Safety
/// Handle must be null or a live Viewer returned by WWNBridgeViewerStart.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerStatus(handle: *const Viewer) -> u32 {
    // SAFETY: The caller retains the live handle throughout this operation.
    unsafe { handle.as_ref() }.map_or(CLOSED, |viewer| {
        viewer.shared.status.load(Ordering::Acquire)
    })
}

/// # Safety
/// Handle must be null or live. The caller owns a non-null returned frame.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPopFrame(handle: *const Viewer) -> *mut ViewerFrame {
    // SAFETY: The caller retains the live handle throughout this operation.
    let Some(viewer) = (unsafe { handle.as_ref() }) else {
        return std::ptr::null_mut();
    };
    let Some(frame) = viewer
        .shared
        .newest
        .lock()
        .ok()
        .and_then(|mut newest| newest.take())
    else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(ViewerFrame::from(frame)))
}

/// # Safety
/// Frame must be null or returned by WWNBridgeViewerPopFrame and freed once.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerFrameFree(frame: *mut ViewerFrame) {
    if frame.is_null() {
        return;
    }
    // SAFETY: The caller transfers the unique frame ownership; the bytes
    // retain exactly the vector pointer, length, and capacity it was issued with.
    unsafe {
        let frame = Box::from_raw(frame);
        drop(Vec::from_raw_parts(
            frame.pixels,
            frame.size,
            frame.capacity,
        ));
    }
}

/// # Safety
/// Handle must be null or live; this only sets its cancellation flag.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerCancel(handle: *const Viewer) {
    // SAFETY: The caller retains the live handle throughout this operation.
    if let Some(viewer) = unsafe { handle.as_ref() } {
        viewer.shared.stop.store(true, Ordering::Release);
    }
}

/// # Safety
/// Unique live handle returned by WWNBridgeViewerStart, freed once. No other
/// call may be in flight. Joins the network worker; use a non-UI cleanup thread.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerFree(handle: *mut Viewer) {
    if !handle.is_null() {
        // SAFETY: The caller transfers unique ownership and no other use remains.
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

/// # Safety
/// Handle is null or live; the caller retains it throughout the call.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPointerStatus(handle:*const Viewer)->u32{
    // SAFETY: Retained live handle.
    unsafe{handle.as_ref()}.map_or(0,|viewer|viewer.shared.pointer.status() as u32)
}
/// # Safety
/// Live handle and valid NUL-terminated token; never persist or log the token.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPointerClaim(handle:*const Viewer,token:*const c_char,width:u32,height:u32)->bool{
    // SAFETY: Retained live handle.
    let Some(viewer)=(unsafe{handle.as_ref()}) else{return false};
    if token.is_null(){return false}
    // SAFETY: Caller provides live NUL-terminated bytes.
    let Ok(token)=unsafe{CStr::from_ptr(token)}.to_str() else{return false};
    viewer.shared.pointer.claim(token.to_owned(),width,height)
}
/// # Safety
/// Retained live handle. Coordinates and displayed-frame dimensions must
/// refer to the actual visible image, not the outer window or letterbox.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPointerMove(handle:*const Viewer,x:u32,y:u32,width:u32,height:u32)->bool{
    // SAFETY: Retained live handle.
    unsafe{handle.as_ref()}.is_some_and(|viewer|viewer.shared.pointer.motion(x,y,width,height))
}
/// # Safety
/// Retained live handle and actual displayed-frame dimensions.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPointerButton(handle:*const Viewer,x:u32,y:u32,width:u32,height:u32,pressed:bool)->bool{
    // SAFETY: Retained live handle.
    unsafe{handle.as_ref()}.is_some_and(|viewer|viewer.shared.pointer.button(x,y,width,height,pressed))
}
/// # Safety
/// Retained live handle. Revokes queued pointer and any held button.
#[no_mangle]
pub unsafe extern "C" fn WWNBridgeViewerPointerRelease(handle:*const Viewer){
    // SAFETY: Retained live handle.
    if let Some(viewer)=unsafe{handle.as_ref()}{viewer.shared.pointer.release();}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ffi_owns_and_frees_actual_rgba_frame() {
        let frame = ViewerFrame::from(CpuFrame {
            width: 1,
            height: 1,
            rgba: vec![1, 2, 3, 255],
        });
        assert_eq!(frame.size, 4);
        // SAFETY: Frame owns the source vector with exact allocation layout.
        unsafe {
            assert_eq!(
                std::slice::from_raw_parts(frame.pixels, frame.size),
                &[1, 2, 3, 255]
            );
            WWNBridgeViewerFrameFree(Box::into_raw(Box::new(frame)));
        }
    }
}
