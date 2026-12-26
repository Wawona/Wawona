//! Native GTK surface adapter for actual authenticated read-only bridge CPU
//! frames and explicitly selected local development clients. Input, hardware
//! import and native toplevel integration remain separate acceptance gates.
mod bridge_viewer {
    //! Actual native read-only Wawona bridge presentation. The selected product
    //! machine ID is the authenticated session identity, not a hardcoded demo.
    use exact_linux::desktop::views::gtk::{self, prelude::*};
    use gtk::{gdk, glib};
    use std::{
        cell::{Cell, RefCell},
        ffi::{c_char, c_void, CString},
        rc::Rc,
        thread,
        time::Duration,
    };

    #[repr(C)]
    struct ViewerFrame {
        width: u32,
        height: u32,
        pixels: *mut u8,
        size: usize,
        capacity: usize,
    }
    #[link(name = "wawona")]
    unsafe extern "C" {
        fn WWNBridgeViewerStart(
            url: *const c_char,
            session: *const c_char,
            token: *const c_char,
        ) -> *mut c_void;
        fn WWNBridgeViewerStatus(handle: *const c_void) -> u32;
        fn WWNBridgeViewerPopFrame(handle: *const c_void) -> *mut ViewerFrame;
        fn WWNBridgeViewerFrameFree(frame: *mut ViewerFrame);
        fn WWNBridgeViewerCancel(handle: *const c_void);
        fn WWNBridgeViewerFree(handle: *mut c_void);
    }

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            // No poll remains when the final Rc drops. Cancel now, join on a
            // background thread so a connection deadline cannot block GTK.
            unsafe {
                WWNBridgeViewerCancel(self.0);
            }
            let address = self.0 as usize;
            if thread::Builder::new()
                .name("wawona-viewer-cleanup".into())
                .spawn(move || unsafe {
                    WWNBridgeViewerFree(address as *mut c_void);
                })
                .is_err()
            {
                unsafe {
                    WWNBridgeViewerFree(self.0);
                }
            }
        }
    }
    struct Pending(*mut ViewerFrame);
    impl Drop for Pending {
        fn drop(&mut self) {
            unsafe {
                WWNBridgeViewerFrameFree(self.0);
            }
        }
    }
    impl Pending {
        fn texture(&self) -> Option<gdk::MemoryTexture> {
            let f = unsafe { &*self.0 };
            let stride = (f.width as usize).checked_mul(4)?;
            let size = stride.checked_mul(f.height as usize)?;
            if f.width == 0
                || f.height == 0
                || f.width > 4096
                || f.height > 4096
                || f.size != size
                || size > 64 * 1024 * 1024
                || f.pixels.is_null()
            {
                return None;
            }
            let bytes = unsafe { std::slice::from_raw_parts(f.pixels, size) }.to_vec();
            Some(gdk::MemoryTexture::new(
                f.width as i32,
                f.height as i32,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(bytes),
                stride,
            ))
        }
    }
    struct Connection {
        handle: Rc<Handle>,
        tick: Option<glib::SourceId>,
        alive: Rc<Cell<bool>>,
    }
    impl Drop for Connection {
        fn drop(&mut self) {
            unsafe {
                WWNBridgeViewerCancel(self.handle.0);
            }
            if let Some(tick) = self.tick.take() {
                if self.alive.replace(false) {
                    tick.remove();
                }
            }
        }
    }
    #[derive(Clone, PartialEq, Eq)]
    struct Identity {
        machine: String,
        client: String,
    }

    pub(super) struct RemoteView {
        pub root: gtk::Box,
        endpoint: gtk::Entry,
        token: gtk::PasswordEntry,
        connection_fields: gtk::Box,
        status: gtk::Label,
        button: gtk::Button,
        picture: gtk::Picture,
        identity: Rc<RefCell<Option<Identity>>>,
        connection: Rc<RefCell<Option<Connection>>>,
    }
    impl RemoteView {
        pub fn new() -> Self {
            let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
            root.set_margin_top(12);
            root.set_margin_bottom(12);
            root.set_margin_start(12);
            root.set_margin_end(12);
            root.set_hexpand(true);
            root.set_vexpand(true);
            let fields = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let endpoint = gtk::Entry::new();
            endpoint.set_placeholder_text(Some("ws://127.0.0.1:8090/ws/machine-id"));
            endpoint.update_property(&[gtk::accessible::Property::Label("Bridge WebSocket URL")]);
            let endpoint_label = gtk::Label::new(Some("Bridge WebSocket URL"));
            endpoint_label.set_xalign(0.0);
            let token = gtk::PasswordEntry::new();
            token.set_show_peek_icon(true);
            token.update_property(&[gtk::accessible::Property::Label("Session token")]);
            let token_label = gtk::Label::new(Some("Session token"));
            token_label.set_xalign(0.0);
            fields.append(&endpoint_label);
            fields.append(&endpoint);
            fields.append(&token_label);
            fields.append(&token);
            let status = gtk::Label::new(Some(
            "Connect to a selected machine through a trusted local tunnel. Read-only CPU frames.",
        ));
            status.set_xalign(0.0);
            status.set_wrap(true);
            let button = gtk::Button::with_label("Connect");
            button.set_halign(gtk::Align::Start);
            let picture = gtk::Picture::new();
            picture.set_hexpand(true);
            picture.set_vexpand(true);
            picture.set_can_shrink(true);
            picture.update_property(&[gtk::accessible::Property::Label(
                "Wayland frame stream, read-only",
            )]);
            root.append(&fields);
            root.append(&button);
            root.append(&status);
            root.append(&picture);
            let identity: Rc<RefCell<Option<Identity>>> = Rc::new(RefCell::new(None));
            let connection: Rc<RefCell<Option<Connection>>> = Rc::new(RefCell::new(None));
            let (selected, active, url, secret, message, image, inputs) = (
                identity.clone(),
                connection.clone(),
                endpoint.clone(),
                token.clone(),
                status.clone(),
                picture.clone(),
                fields.clone(),
            );
            button.connect_clicked(move |button| {
                if active.borrow_mut().take().is_some() {
                    image.set_paintable(None::<&gdk::Paintable>);
                    message.set_text("Disconnected");
                    inputs.set_visible(true);
                    button.set_label("Connect");
                    return;
                }
                let Some(id) = selected.borrow().clone() else {
                    return;
                };
                let (Ok(url), Ok(session), Ok(token)) = (
                    CString::new(url.text().as_str()),
                    CString::new(id.machine),
                    CString::new(secret.text().as_str()),
                ) else {
                    message.set_text("Invalid bridge connection fields.");
                    return;
                };
                // Credential is in memory only, cleared before network activity.
                secret.set_text("");
                let raw =
                    unsafe { WWNBridgeViewerStart(url.as_ptr(), session.as_ptr(), token.as_ptr()) };
                if raw.is_null() {
                    message.set_text("Bridge connection unavailable.");
                    return;
                }
                let handle = Rc::new(Handle(raw));
                message.set_text("Connecting to authenticated bridge…");
                button.set_label("Disconnect");
                inputs.set_visible(false);
                let (poll_handle, poll_message, poll_image, poll_button, poll_inputs) = (
                    handle.clone(),
                    message.clone(),
                    image.clone(),
                    button.clone(),
                    inputs.clone(),
                );
                let weak = Rc::downgrade(&active);
                let alive = Rc::new(Cell::new(true));
                let tick_alive = alive.clone();
                let tick = glib::timeout_add_local(Duration::from_millis(16), move || {
                    let state = unsafe { WWNBridgeViewerStatus(poll_handle.0) };
                    match state {
                        0 => {}
                        1 => poll_message.set_text("Authenticated (awaiting frames, read-only)"),
                        2 => {
                            let raw = unsafe { WWNBridgeViewerPopFrame(poll_handle.0) };
                            if !raw.is_null() {
                                if let Some(texture) = Pending(raw).texture() {
                                    poll_image.set_paintable(Some(&texture));
                                    poll_message
                                        .set_text("Live Wayland CPU frame stream · read-only");
                                }
                            }
                        }
                        _ => {
                            poll_image.set_paintable(None::<&gdk::Paintable>);
                            poll_message.set_text(match state {
                            4 => "Bridge session authentication failed.",
                            5 => "Bridge sent an invalid or oversized CPU frame.",
                            6 => "Bridge connection unavailable.",
                            7 => {
                                "Use a selected-session loopback endpoint and valid session token."
                            }
                            _ => "Stream closed.",
                        });
                            tick_alive.set(false);
                            poll_button.set_label("Connect");
                            poll_inputs.set_visible(true);
                            if let Some(slot) = weak.upgrade() {
                                slot.borrow_mut().take();
                            }
                            return glib::ControlFlow::Break;
                        }
                    }
                    glib::ControlFlow::Continue
                });
                *active.borrow_mut() = Some(Connection {
                    handle,
                    tick: Some(tick),
                    alive,
                });
            });
            Self {
                root,
                endpoint,
                token,
                connection_fields: fields,
                status,
                button,
                picture,
                identity,
                connection,
            }
        }
        pub fn set_session(&self, machine: &str, client: &str) {
            let next = Identity {
                machine: machine.into(),
                client: client.into(),
            };
            if self.identity.borrow().as_ref() == Some(&next) {
                return;
            }
            self.reset();
            *self.identity.borrow_mut() = Some(next);
            self.endpoint
                .set_text(&format!("ws://127.0.0.1:8090/ws/{machine}"));
            self.root.set_visible(true);
        }
        pub fn hide(&self) {
            self.reset();
            *self.identity.borrow_mut() = None;
            self.root.set_visible(false);
        }
        fn reset(&self) {
            self.connection.borrow_mut().take();
            self.token.set_text("");
            self.picture.set_paintable(None::<&gdk::Paintable>);
            self.status.set_text(
            "Connect to a selected machine through a trusted local tunnel. Read-only CPU frames.",
        );
            self.button.set_label("Connect");
            self.connection_fields.set_visible(true);
        }
    }
    impl Drop for RemoteView {
        fn drop(&mut self) {
            self.reset();
        }
    }
}
use super::api::wayland_present::{Events, Implementation, Props};
use bridge_viewer::RemoteView;
use exact_linux::desktop::views::gtk::{self, prelude::*};
use gtk::{gdk, glib};
use std::{
    cell::Cell,
    ffi::{c_char, c_void, CString},
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, TryRecvError},
        Arc,
    },
    thread,
    time::Duration,
};

#[repr(C)]
struct Buffer {
    window_id: u64,
    surface_id: u32,
    buffer_id: u64,
    width: u32,
    height: u32,
    stride: u32,
    format: u32,
    pixels: *mut u8,
    size: usize,
    capacity: usize,
    iosurface_id: u32,
    cpu_y_flip: u8,
    pad_present: [u8; 3],
    top_origin_row_reverse: u8,
    pad_scale: [u8; 3],
    buffer_scale: u32,
    content_seq: u64,
}
const _: () = {
    assert!(std::mem::offset_of!(Buffer, size) == 48);
    assert!(std::mem::offset_of!(Buffer, content_seq) == 80);
};
#[link(name = "wawona")]
unsafe extern "C" {
    fn WWNCoreNew() -> *mut c_void;
    fn WWNCoreStartIsolated(core: *mut c_void, socket: *const c_char) -> bool;
    fn WWNCoreStop(core: *mut c_void) -> bool;
    fn WWNCoreFree(core: *mut c_void);
    fn WWNCoreProcessEvents(core: *mut c_void) -> bool;
    fn WWNCoreSetOutputSize(core: *mut c_void, width: u32, height: u32, scale: f32);
    fn WWNCorePopPendingBuffer(core: *mut c_void) -> *mut Buffer;
    fn WWNBufferDataFree(buffer: *mut Buffer);
}
struct Core(*mut c_void);
impl Drop for Core {
    fn drop(&mut self) {
        unsafe {
            WWNCoreStop(self.0);
            WWNCoreFree(self.0);
        }
    }
}
struct Pending(*mut Buffer);
impl Drop for Pending {
    fn drop(&mut self) {
        unsafe {
            WWNBufferDataFree(self.0);
        }
    }
}
struct Runtime(PathBuf);
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Runtime {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // The directory creation is exclusive; never remove an existing path.
        let base = std::env::temp_dir().canonicalize()?;
        for _ in 0..128 {
            let path = base.join(format!(
                "wwn-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "private session path unavailable",
        ))
    }
}
struct Client(Child);
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Frame {
    width: i32,
    height: i32,
    bytes: Vec<u8>,
}
fn frame(p: &Pending) -> Option<Frame> {
    copy_buffer(unsafe { &*p.0 })
}
fn copy_buffer(b: &Buffer) -> Option<Frame> {
    let (w, h, stride) = (b.width as usize, b.height as usize, b.stride as usize);
    let row = w.checked_mul(4)?;
    let len = stride.checked_mul(h)?;
    if w == 0
        || h == 0
        || w > 8192
        || h > 8192
        || stride < row
        || len > b.size
        || b.size > 64 * 1024 * 1024
        || b.iosurface_id != 0
        || b.format > 1
        || b.pixels.is_null()
    {
        return None;
    }
    let source = unsafe { std::slice::from_raw_parts(b.pixels, len) };
    let mut bytes = Vec::with_capacity(row * h);
    for y in 0..h {
        let sy = if b.top_origin_row_reverse != 0 {
            h - 1 - y
        } else {
            y
        };
        bytes.extend_from_slice(&source[sy * stride..sy * stride + row]);
    }
    if b.format == 1 {
        for p in bytes.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Some(Frame {
        width: w as i32,
        height: h as i32,
        bytes,
    })
}
fn run_local(stop: &AtomicBool, tx: &mpsc::SyncSender<Frame>) -> Result<(), String> {
    let dir = Runtime::new().map_err(|e| e.to_string())?;
    let socket = dir.0.join("wayland-0");
    let path = CString::new(socket.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
    let raw = unsafe { WWNCoreNew() };
    if raw.is_null() {
        return Err("core unavailable".into());
    }
    let core = Core(raw);
    unsafe {
        WWNCoreSetOutputSize(raw, 800, 600, 1.0);
    }
    if !unsafe { WWNCoreStartIsolated(raw, path.as_ptr()) } {
        return Err("local Wayland server unavailable".into());
    }
    // Only this explicit trusted development fixture is admitted. No shell,
    // arbitrary command from a profile, nor inherited WAYLAND_SOCKET.
    let mut client = Client(
        Command::new("gtk4-demo")
            .env("XDG_RUNTIME_DIR", &dir.0)
            .env("WAYLAND_DISPLAY", "wayland-0")
            .env("GDK_BACKEND", "wayland")
            .env("GSK_RENDERER", "cairo")
            .env_remove("WAYLAND_SOCKET")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?,
    );
    while !stop.load(Ordering::Acquire) {
        if client.0.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Err("local client exited".into());
        }
        if !unsafe { WWNCoreProcessEvents(core.0) } {
            return Err("local compositor dispatch failed".into());
        }
        // Bounded work per turn. Latest frame wins; do not accumulate stale pixels.
        let mut latest = None;
        for _ in 0..32 {
            let p = unsafe { WWNCorePopPendingBuffer(core.0) };
            if p.is_null() {
                break;
            }
            if let Some(f) = frame(&Pending(p)) {
                latest = Some(f)
            }
        }
        if let Some(f) = latest {
            if let Err(mpsc::TrySendError::Disconnected(_)) = tx.try_send(f) {
                break;
            }
        }
        thread::sleep(Duration::from_millis(8));
    }
    Ok(())
}
struct Session {
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
    tick: Option<glib::SourceId>,
    tick_alive: Rc<Cell<bool>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.tick.take() {
            if self.tick_alive.replace(false) {
                t.remove();
            }
        }
        // The core and child are owned and cleaned up by the worker, never by GTK.
        if let Some(join) = self.join.take() {
            let _ = thread::Builder::new()
                .name("wawona-local-cleanup".into())
                .spawn(move || {
                    let _ = join.join();
                });
        }
    }
}
pub struct WaylandPresent {
    root: gtk::Box,
    picture: gtk::Picture,
    status: gtk::Label,
    session: Option<Session>,
    key: Option<String>,
    remote: RemoteView,
}
impl Implementation for WaylandPresent {
    fn new(_events: Events) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let status = gtk::Label::new(Some("No client attached"));
        status.set_wrap(true);
        let picture = gtk::Picture::new();
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_can_shrink(true);
        root.append(&status);
        root.append(&picture);
        let remote = RemoteView::new();
        remote.root.set_visible(false);
        root.append(&remote.root);
        Self {
            root,
            picture,
            status,
            session: None,
            key: None,
            remote,
        }
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn update(&mut self, props: Props) {
        let local = props.port_command.as_deref() == Some("gtk4-demo")
            && props.host.as_deref().unwrap_or("").is_empty()
            && props.user.as_deref().unwrap_or("").is_empty()
            && props.port.as_deref().unwrap_or("").is_empty();
        let key = if local {
            Some(format!(
                "{}:{}",
                props.machine_id,
                props.client_key.as_deref().unwrap_or("")
            ))
        } else {
            None
        };
        if local && key == self.key && self.session.is_some() {
            return;
        }
        self.session.take();
        self.key = key;
        self.picture.set_paintable(None::<&gdk::Paintable>);
        if !local {
            self.status.set_visible(false);
            self.picture.set_visible(false);
            self.remote
                .set_session(&props.machine_id, props.client_key.as_deref().unwrap_or(""));
            return;
        }
        self.remote.hide();
        self.status.set_visible(true);
        self.picture.set_visible(true);
        self.status
            .set_text("Starting local Wayland development client…");
        let (frames, rx) = mpsc::sync_channel(1);
        let (result_tx, result_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let join = match thread::Builder::new()
            .name("wawona-local-client".into())
            .spawn(move || {
                let _ = result_tx.send(run_local(&flag, &frames));
            }) {
            Ok(j) => j,
            Err(e) => {
                self.status
                    .set_text(&format!("Local client unavailable: {e}"));
                return;
            }
        };
        let picture = self.picture.clone();
        let status = self.status.clone();
        let tick_alive = Rc::new(Cell::new(true));
        let alive = tick_alive.clone();
        let tick = glib::timeout_add_local(Duration::from_millis(16), move || {
            if let Ok(f) = rx.try_recv() {
                let stride = f.width as usize * 4;
                let bytes = glib::Bytes::from_owned(f.bytes);
                let texture = gdk::MemoryTexture::new(
                    f.width,
                    f.height,
                    gdk::MemoryFormat::B8g8r8a8Premultiplied,
                    &bytes,
                    stride,
                );
                picture.set_paintable(Some(&texture));
                status.set_text("Local CPU client preview · input not connected");
            }
            match result_rx.try_recv() {
                Ok(Err(e)) => {
                    picture.set_paintable(None::<&gdk::Paintable>);
                    status.set_text(&format!("Local client unavailable: {e}"));
                    alive.set(false);
                    return glib::ControlFlow::Break;
                }
                Ok(Ok(())) | Err(TryRecvError::Disconnected) => {
                    status.set_text("Local client stopped");
                    alive.set(false);
                    return glib::ControlFlow::Break;
                }
                Err(TryRecvError::Empty) => {}
            }
            glib::ControlFlow::Continue
        });
        self.session = Some(Session {
            stop,
            join: Some(join),
            tick: Some(tick),
            tick_alive,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn padded_xrgb_rows_and_top_origin_are_preserved() {
        let mut pixels = [1u8, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0];
        let mut b = Buffer {
            window_id: 0,
            surface_id: 0,
            buffer_id: 0,
            width: 1,
            height: 2,
            stride: 8,
            format: 1,
            pixels: pixels.as_mut_ptr(),
            size: pixels.len(),
            capacity: pixels.len(),
            iosurface_id: 0,
            cpu_y_flip: 0,
            pad_present: [0; 3],
            top_origin_row_reverse: 1,
            pad_scale: [0; 3],
            buffer_scale: 1,
            content_seq: 0,
        };
        assert_eq!(copy_buffer(&b).unwrap().bytes, [5, 6, 7, 255, 1, 2, 3, 255]);
        b.format = 0;
        b.top_origin_row_reverse = 0;
        assert_eq!(copy_buffer(&b).unwrap().bytes, [1, 2, 3, 4, 5, 6, 7, 8]);
        b.size = 15;
        assert!(copy_buffer(&b).is_none());
    }
}
