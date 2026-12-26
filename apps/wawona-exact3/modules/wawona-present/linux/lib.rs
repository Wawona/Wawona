//! Native authenticated Wawona bridge CPU frames. Pointer control is optional,
//! independently authorized and tied to the actual fitted visible image.
mod bridge_viewer {
 use exact_linux::desktop::views::gtk::{self,prelude::*};
 use gtk::{gdk,glib};
 use std::{cell::{Cell,RefCell},ffi::{c_char,c_void,CString},rc::Rc,thread,time::Duration};
 #[repr(C)]
 struct ViewerFrame{width:u32,height:u32,pixels:*mut u8,size:usize,capacity:usize}
 #[link(name="wawona")]
 unsafe extern "C"{
  fn WWNBridgeViewerStart(url:*const c_char,session:*const c_char,token:*const c_char)->*mut c_void;
  fn WWNBridgeViewerStatus(handle:*const c_void)->u32;
  fn WWNBridgeViewerPopFrame(handle:*const c_void)->*mut ViewerFrame;
  fn WWNBridgeViewerFrameFree(frame:*mut ViewerFrame);
  fn WWNBridgeViewerCancel(handle:*const c_void);
  fn WWNBridgeViewerFree(handle:*mut c_void);
  fn WWNBridgeViewerPointerStatus(handle:*const c_void)->u32;
  fn WWNBridgeViewerPointerClaim(handle:*const c_void,token:*const c_char,width:u32,height:u32)->bool;
  fn WWNBridgeViewerPointerMove(handle:*const c_void,x:u32,y:u32,width:u32,height:u32)->bool;
  fn WWNBridgeViewerPointerButton(handle:*const c_void,x:u32,y:u32,width:u32,height:u32,pressed:bool)->bool;
  fn WWNBridgeViewerPointerRelease(handle:*const c_void);
 }
 struct Handle(*mut c_void);
 impl Drop for Handle{fn drop(&mut self){
  unsafe{WWNBridgeViewerCancel(self.0);}
  let address=self.0 as usize;
  if thread::Builder::new().name("wawona-viewer-cleanup".into()).spawn(move||unsafe{WWNBridgeViewerFree(address as *mut c_void);}).is_err(){
   unsafe{WWNBridgeViewerFree(self.0);}
  }
 }}
 struct Pending(*mut ViewerFrame);
 impl Drop for Pending{fn drop(&mut self){unsafe{WWNBridgeViewerFrameFree(self.0);}}}
 impl Pending{fn texture(&self)->Option<(gdk::MemoryTexture,(u32,u32))>{
  let f=unsafe{&*self.0}; let stride=(f.width as usize).checked_mul(4)?;let size=stride.checked_mul(f.height as usize)?;
  if f.width==0||f.height==0||f.width>4096||f.height>4096||f.size!=size||size>64*1024*1024||f.pixels.is_null(){return None}
  let bytes=unsafe{std::slice::from_raw_parts(f.pixels,size)}.to_vec();
  Some((gdk::MemoryTexture::new(f.width as i32,f.height as i32,gdk::MemoryFormat::R8g8b8a8,&glib::Bytes::from_owned(bytes),stride),(f.width,f.height)))
 }}
 struct Connection{handle:Rc<Handle>,tick:Option<glib::SourceId>,alive:Rc<Cell<bool>>}
 impl Drop for Connection{fn drop(&mut self){
  unsafe{WWNBridgeViewerPointerRelease(self.handle.0);WWNBridgeViewerCancel(self.handle.0);}
  if let Some(tick)=self.tick.take(){if self.alive.replace(false){tick.remove();}}
 }}
 type Slot=Rc<RefCell<Option<Connection>>>;
 #[derive(Clone,PartialEq,Eq)]
 struct Identity{machine:String,client:String}

 // GtkPicture uses Contain. Map only the fitted content, never its letterbox;
 // retain exact source geometry for the server's lease verification.
 fn fitted_point(allocation:(i32,i32),frame:(u32,u32),x:f64,y:f64)->Option<(u32,u32)>{
  let (w,h)=(f64::from(allocation.0),f64::from(allocation.1));let (fw,fh)=(f64::from(frame.0),f64::from(frame.1));
  if !x.is_finite()||!y.is_finite()||w<=0.0||h<=0.0||fw<=0.0||fh<=0.0{return None}
  let scale=(w/fw).min(h/fh);let (ox,oy)=((w-fw*scale)/2.0,(h-fh*scale)/2.0);
  if x<ox||y<oy||x>=ox+fw*scale||y>=oy+fh*scale{return None}
  Some((((x-ox)/scale).floor().min(fw-1.0) as u32,((y-oy)/scale).floor().min(fh-1.0) as u32))
 }
 fn native_pointer(controller:&impl IsA<gtk::EventController>)->bool{
  controller.current_event_device().is_some_and(|device|matches!(device.source(),gdk::InputSource::Mouse|gdk::InputSource::Touchpad))
 }
 #[derive(Clone)]
 struct PointerUi{
  details:gtk::Expander,token:gtk::PasswordEntry,claim:gtk::Button,release:gtk::Button,
  geometry:Rc<Cell<(u32,u32)>>,held:Rc<Cell<bool>>,seen:Rc<Cell<u32>>,
 }
 impl PointerUi{
  fn new()->Self{
   let token=gtk::PasswordEntry::new();
   token.set_show_peek_icon(true);token.update_property(&[gtk::accessible::Property::Label("Pointer control token")]);
   let claim=gtk::Button::with_label("Enable pointer control");
   let release=gtk::Button::with_label("Release pointer control");
   let row=gtk::Box::new(gtk::Orientation::Horizontal,6);token.set_hexpand(true);
   row.append(&token);row.append(&claim);
   let details=gtk::Expander::new(Some("Pointer control"));details.set_child(Some(&row));
   details.set_visible(false);release.set_visible(false);
   Self{details,token,claim,release,geometry:Rc::new(Cell::new((0,0))),held:Rc::new(Cell::new(false)),seen:Rc::new(Cell::new(u32::MAX))}
  }
  fn revoke(held:&Cell<bool>,active:&Slot){
   held.set(false);
   if let Some(connection)=active.borrow().as_ref(){unsafe{WWNBridgeViewerPointerRelease(connection.handle.0);}}
  }
  fn reset(&self){
   self.geometry.set((0,0));self.held.set(false);self.token.set_text("");self.details.set_visible(false);self.release.set_visible(false);self.details.set_expanded(false);self.seen.set(u32::MAX);
  }
  fn update(&self,status:u32,picture:&gtk::Picture,message:&gtk::Label){
   if self.seen.replace(status)==status{return}
   self.details.set_visible(matches!(status,1|2|4));
   self.claim.set_sensitive(matches!(status,1|4));self.token.set_sensitive(matches!(status,1|4));
   self.release.set_visible(matches!(status,2|3|5));self.release.set_sensitive(status!=5);
   if status!=3{self.held.set(false);}
   match status{
    3=>{self.details.set_expanded(false);picture.update_property(&[gtk::accessible::Property::Label("Wayland frame stream, pointer control")]);message.set_text("Live Wayland CPU frame stream · pointer control");}
    2=>{message.set_text("Requesting pointer control…");}
    4=>{self.details.set_expanded(true);picture.update_property(&[gtk::accessible::Property::Label("Wayland frame stream, read-only")]);message.set_text("Pointer control denied · read-only");}
    5=>{message.set_text("Releasing pointer control…");}
    _=>{picture.update_property(&[gtk::accessible::Property::Label("Wayland frame stream, read-only")]);message.set_text("Live Wayland CPU frame stream · read-only");}
   }
  }
  fn install(&self,picture:&gtk::Picture,active:&Slot){
   let (geometry,slot,secret)=(self.geometry.clone(),active.clone(),self.token.clone());
   self.claim.connect_clicked(move |_|{
    let Some(handle)=slot.borrow().as_ref().map(|c|c.handle.clone()) else{return};
    let Ok(token)=CString::new(secret.text().as_str()) else{return};secret.set_text("");
    let (w,h)=geometry.get();
    if !unsafe{WWNBridgeViewerPointerClaim(handle.0,token.as_ptr(),w,h)}{return}
   });
   let (held,slot)=(self.held.clone(),active.clone());self.release.connect_clicked(move |_|Self::revoke(&held,&slot));
   let motion=gtk::EventControllerMotion::new();let (dimensions,held,slot,image)=(self.geometry.clone(),self.held.clone(),active.clone(),picture.downgrade());
   motion.connect_motion(move |controller,x,y|{
    if !native_pointer(controller){return}
    let Some(handle)=slot.borrow().as_ref().map(|c|c.handle.clone()) else{return};
    let Some(image)=image.upgrade() else{Self::revoke(&held,&slot);return};
    let geometry=dimensions.get();
    if let Some((x,y))=fitted_point((image.width(),image.height()),geometry,x,y){
     unsafe{WWNBridgeViewerPointerMove(handle.0,x,y,geometry.0,geometry.1);}
    } else if held.get(){Self::revoke(&held,&slot);}
   });
   let (held,slot)=(self.held.clone(),active.clone());motion.connect_leave(move |_|{if held.get(){Self::revoke(&held,&slot);}});
   picture.add_controller(motion);
   let click=gtk::GestureClick::new();click.set_button(1);
   let (dimensions,held,slot,image)=(self.geometry.clone(),self.held.clone(),active.clone(),picture.downgrade());
   click.connect_pressed(move |gesture,_,x,y|{
    if !native_pointer(gesture)||held.get(){return}
    let Some(handle)=slot.borrow().as_ref().map(|c|c.handle.clone()) else{return};
    if unsafe{WWNBridgeViewerPointerStatus(handle.0)}!=3{return}
    let Some(image)=image.upgrade() else{Self::revoke(&held,&slot);return};
    let geometry=dimensions.get();
    if let Some((x,y))=fitted_point((image.width(),image.height()),geometry,x,y){
     image.grab_focus();
     if unsafe{WWNBridgeViewerPointerButton(handle.0,x,y,geometry.0,geometry.1,true)}{held.set(true);}
    }
   });
   let (dimensions,held,slot,image)=(self.geometry.clone(),self.held.clone(),active.clone(),picture.downgrade());
   click.connect_released(move |gesture,_,x,y|{
    if !held.replace(false){return}
    if !native_pointer(gesture){Self::revoke(&held,&slot);return}
    let Some(handle)=slot.borrow().as_ref().map(|c|c.handle.clone()) else{return};
    let Some(image)=image.upgrade() else{Self::revoke(&held,&slot);return};
    let geometry=dimensions.get();
    if let Some((x,y))=fitted_point((image.width(),image.height()),geometry,x,y){
     if !unsafe{WWNBridgeViewerPointerButton(handle.0,x,y,geometry.0,geometry.1,false)}{Self::revoke(&held,&slot);}
    }else{Self::revoke(&held,&slot);}
   });
   let (held,slot)=(self.held.clone(),active.clone());click.connect_cancel(move |_,_|Self::revoke(&held,&slot));
   picture.add_controller(click);
   let focus=gtk::EventControllerFocus::new();let (held,slot)=(self.held.clone(),active.clone());
   focus.connect_leave(move |_|Self::revoke(&held,&slot));picture.add_controller(focus);
   let (held,slot)=(self.held.clone(),active.clone());picture.connect_unmap(move |_|Self::revoke(&held,&slot));
  }
 }
 pub(super) struct RemoteView{
  pub root:gtk::Box,endpoint:gtk::Entry,token:gtk::PasswordEntry,connection_fields:gtk::Box,status:gtk::Label,
  button:gtk::Button,picture:gtk::Picture,identity:Rc<RefCell<Option<Identity>>>,connection:Slot,pointer:PointerUi,
 }
 impl RemoteView{
  pub fn new()->Self{
   let root=gtk::Box::new(gtk::Orientation::Vertical,6);
   root.set_margin_top(8);root.set_margin_bottom(8);root.set_margin_start(10);root.set_margin_end(10);
   root.set_hexpand(true);root.set_vexpand(true);
   let fields=gtk::Box::new(gtk::Orientation::Vertical,6);
   let endpoint=gtk::Entry::new();endpoint.set_placeholder_text(Some("ws://127.0.0.1:8090/ws/machine-id"));
   endpoint.update_property(&[gtk::accessible::Property::Label("Bridge WebSocket URL")]);
   let endpoint_label=gtk::Label::new(Some("Bridge WebSocket URL"));endpoint_label.set_xalign(0.0);
   let token=gtk::PasswordEntry::new();token.set_show_peek_icon(true);token.update_property(&[gtk::accessible::Property::Label("Session token")]);
   let token_label=gtk::Label::new(Some("Session token"));token_label.set_xalign(0.0);
   fields.append(&endpoint_label);fields.append(&endpoint);fields.append(&token_label);fields.append(&token);
   let status=gtk::Label::new(Some("Connect through a trusted local tunnel. Read-only until separately authorized."));
   status.set_xalign(0.0);status.set_wrap(true);status.set_hexpand(true);
   let button=gtk::Button::with_label("Connect");
   let picture=gtk::Picture::new();picture.set_hexpand(true);picture.set_vexpand(true);picture.set_can_shrink(true);
   picture.set_content_fit(gtk::ContentFit::Contain);picture.set_focusable(true);
   picture.update_property(&[gtk::accessible::Property::Label("Wayland frame stream, read-only")]);
   let identity=Rc::new(RefCell::new(None::<Identity>));let connection=Rc::new(RefCell::new(None::<Connection>));
   let pointer=PointerUi::new();pointer.install(&picture,&connection);
   // One stock native session toolbar; pointer credentials stay collapsed,
   // never permanently consume useful presentation height.
   let toolbar=gtk::Box::new(gtk::Orientation::Horizontal,6);
   toolbar.append(&status);toolbar.append(&pointer.release);toolbar.append(&button);
   root.append(&fields);root.append(&toolbar);root.append(&pointer.details);root.append(&picture);
   let (selected,active,url,secret,message,image,inputs,controls)=(identity.clone(),connection.clone(),endpoint.clone(),token.clone(),status.clone(),picture.clone(),fields.clone(),pointer.clone());
   button.connect_clicked(move |button|{
    if active.borrow_mut().take().is_some(){
     controls.reset();image.set_paintable(None::<&gdk::Paintable>);message.set_text("Disconnected");inputs.set_visible(true);button.set_label("Connect");return;
    }
    let Some(id)=selected.borrow().clone()else{return};
    let (Ok(url),Ok(session),Ok(token))=(CString::new(url.text().as_str()),CString::new(id.machine),CString::new(secret.text().as_str()))else{message.set_text("Invalid bridge connection fields.");return;};
    secret.set_text("");
    let raw=unsafe{WWNBridgeViewerStart(url.as_ptr(),session.as_ptr(),token.as_ptr())};
    if raw.is_null(){message.set_text("Bridge connection unavailable.");return;}
    let handle=Rc::new(Handle(raw));message.set_text("Connecting to authenticated bridge…");button.set_label("Disconnect");inputs.set_visible(false);
    let (poll_handle,poll_message,poll_image,poll_button,poll_inputs,poll_controls)=(handle.clone(),message.clone(),image.clone(),button.clone(),inputs.clone(),controls.clone());
    let weak=Rc::downgrade(&active);let alive=Rc::new(Cell::new(true));let tick_alive=alive.clone();
    let tick=glib::timeout_add_local(Duration::from_millis(16),move||{
     let state=unsafe{WWNBridgeViewerStatus(poll_handle.0)};
     match state{
      0=>{},
      1=>poll_message.set_text("Authenticated (awaiting frames, read-only)"),
      2=>{
       let raw=unsafe{WWNBridgeViewerPopFrame(poll_handle.0)};
       if !raw.is_null(){if let Some((texture,geometry))=Pending(raw).texture(){
        if poll_controls.geometry.replace(geometry)!=geometry{poll_controls.held.set(false);}
        poll_image.set_paintable(Some(&texture));
       }}
       if poll_controls.geometry.get()!=(0,0){poll_controls.update(unsafe{WWNBridgeViewerPointerStatus(poll_handle.0)},&poll_image,&poll_message);}
      },
      _=>{
       poll_controls.reset();poll_image.set_paintable(None::<&gdk::Paintable>);
       poll_message.set_text(match state{4=>"Bridge session authentication failed.",5=>"Bridge sent an invalid or oversized CPU frame.",6=>"Bridge connection unavailable.",7=>"Use a selected-session loopback endpoint and valid session token.",_=>"Stream closed."});
       tick_alive.set(false);poll_button.set_label("Connect");poll_inputs.set_visible(true);
       if let Some(slot)=weak.upgrade(){slot.borrow_mut().take();}
       return glib::ControlFlow::Break;
      }
     }
     glib::ControlFlow::Continue
    });
    *active.borrow_mut()=Some(Connection{handle,tick:Some(tick),alive});
   });
   Self{root,endpoint,token,connection_fields:fields,status,button,picture,identity,connection,pointer}
  }
  pub fn set_session(&self,machine:&str,client:&str){
   let next=Identity{machine:machine.into(),client:client.into()};if self.identity.borrow().as_ref()==Some(&next){return}
   self.reset();*self.identity.borrow_mut()=Some(next);self.endpoint.set_text(&format!("ws://127.0.0.1:8090/ws/{machine}"));self.root.set_visible(true);
  }
  pub fn hide(&self){self.reset();*self.identity.borrow_mut()=None;self.root.set_visible(false);}
  fn reset(&self){
   self.connection.borrow_mut().take();self.pointer.reset();self.token.set_text("");self.picture.set_paintable(None::<&gdk::Paintable>);
   self.status.set_text("Connect through a trusted local tunnel. Read-only until separately authorized.");self.button.set_label("Connect");self.connection_fields.set_visible(true);
  }
 }
 impl Drop for RemoteView{fn drop(&mut self){self.reset();}}
 #[cfg(test)]
 mod tests{
  use super::fitted_point;
  #[test] fn actual_contain_coordinates_reject_letterbox_and_edges(){
   assert_eq!(fitted_point((1000,500),(96,64),125.1,0.1),Some((0,0)));
   assert_eq!(fitted_point((1000,500),(96,64),124.9,250.0),None);
   assert_eq!(fitted_point((1000,500),(96,64),500.0,250.0),Some((48,32)));
   assert_eq!(fitted_point((1000,500),(96,64),875.0,250.0),None);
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
