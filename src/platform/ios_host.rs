//! Pure-Rust iOS application host (no Swift / ObjC product sources).
//!
//! Boots `UIApplicationMain`, a `UIWindow`, and a full-screen `CAMetalLayer`
//! via `objc2`. Local `cargo xtask ios-dev` builds the `wawona-ios` bin and
//! ldid-signs an IPA. App Store CI links `libwawona.a` and calls
//! [`ios_app_main`] from `ios/shim.c`.
//!
//! Layer + device pointers are published through [`metal_present_handles`] for
//! the Wayland present path. Lifecycle only:
//! `docs/agent-rules/wawona-ios-rust-host.md`.

use std::cell::OnceCell;
use std::ffi::{c_char, c_int};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::AnyClass;
use objc2::{define_class, msg_send, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGRect, CGSize};
use objc2_foundation::{ns_string, NSObject, NSObjectProtocol};
use objc2_metal::{MTLCreateSystemDefaultDevice, MTLDevice, MTLPixelFormat};
use objc2_quartz_core::CAMetalLayer;
use objc2_ui_kit::{
    UIApplication, UIApplicationDelegate, UIColor, UIScreen, UIView, UIViewController, UIWindow,
};

/// Raw Metal handles for compositor / Exact present glue.
#[derive(Clone, Copy, Debug)]
pub struct MetalPresentHandles {
    pub device: NonNull<std::ffi::c_void>,
    pub layer: NonNull<std::ffi::c_void>,
}

// Store as usize so OnceLock stays Sync (NonNull is !Sync).
static METAL_DEVICE: AtomicUsize = AtomicUsize::new(0);
static METAL_LAYER: AtomicUsize = AtomicUsize::new(0);
static METAL_READY: OnceLock<()> = OnceLock::new();

/// Published after the root Metal layer is attached.
pub fn metal_present_handles() -> Option<MetalPresentHandles> {
    METAL_READY.get()?;
    let device = METAL_DEVICE.load(Ordering::Acquire);
    let layer = METAL_LAYER.load(Ordering::Acquire);
    if device == 0 || layer == 0 {
        return None;
    }
    Some(MetalPresentHandles {
        device: NonNull::new(device as *mut _).expect("device"),
        layer: NonNull::new(layer as *mut _).expect("layer"),
    })
}

fn publish_handles(device: &ProtocolObject<dyn MTLDevice>, layer: &CAMetalLayer) {
    let device_ptr = std::ptr::from_ref(device) as *const _ as usize;
    let layer_ptr = std::ptr::from_ref(layer) as *const _ as usize;
    METAL_DEVICE.store(device_ptr, Ordering::Release);
    METAL_LAYER.store(layer_ptr, Ordering::Release);
    let _ = METAL_READY.set(());
}

fn attach_metal_layer(view: &UIView) {
    let Some(device) = MTLCreateSystemDefaultDevice() else {
        tracing::error!("ios-rust-host: MTLCreateSystemDefaultDevice returned nil");
        return;
    };
    let layer = CAMetalLayer::new();
    let bounds = view.bounds();
    layer.setFrame(bounds);
    layer.setDevice(Some(&device));
    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    layer.setFramebufferOnly(true);
    layer.setDrawableSize(CGSize {
        width: f64::from(bounds.size.width as f32).max(1.0),
        height: f64::from(bounds.size.height as f32).max(1.0),
    });
    let root = view.layer();
    root.addSublayer(&layer);
    view.setBackgroundColor(Some(&UIColor::blackColor()));
    publish_handles(&device, &layer);
    tracing::info!("ios-rust-host: CAMetalLayer attached");
}

#[derive(Default)]
pub struct RootIvars;

define_class!(
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    #[name = "WwnRootViewController"]
    #[ivars = RootIvars]
    pub struct RootViewController;

    impl RootViewController {
        #[unsafe(method(loadView))]
        fn load_view(&self) {
            let mtm = MainThreadMarker::from(self);
            let screen = UIScreen::mainScreen(mtm);
            let frame: CGRect = screen.bounds();
            let view = UIView::initWithFrame(UIView::alloc(mtm), frame);
            attach_metal_layer(&view);
            self.setView(Some(&view));
        }
    }
);

impl RootViewController {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RootIvars);
        unsafe { msg_send![super(this), init] }
    }
}

#[derive(Default)]
pub struct AppDelegateIvars {
    window: OnceCell<Retained<UIWindow>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WwnAppDelegate"]
    #[ivars = AppDelegateIvars]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl UIApplicationDelegate for AppDelegate {
        #[unsafe(method(application:didFinishLaunchingWithOptions:))]
        fn did_finish_launching(
            &self,
            _application: &UIApplication,
            _launch_options: Option<&objc2_foundation::NSDictionary>,
        ) -> bool {
            let mtm = MainThreadMarker::from(self);
            let screen = UIScreen::mainScreen(mtm);
            let window = UIWindow::initWithFrame(UIWindow::alloc(mtm), screen.bounds());
            let vc = RootViewController::new(mtm);
            window.setRootViewController(Some(&vc));
            window.setBackgroundColor(Some(&UIColor::blackColor()));
            window.makeKeyAndVisible();
            let _ = self.ivars().window.set(window);
            true
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(AppDelegateIvars::default());
        unsafe { msg_send![super(this), init] }
    }
}

/// Shared entry for the local `wawona-ios` binary and the CI C shim.
///
/// `argc`/`argv` are accepted for ABI compatibility with `ios/shim.c`. UIKit's
/// Rust binding ignores them and reads process argv itself.
#[no_mangle]
pub extern "C" fn ios_app_main(_argc: c_int, _argv: *mut *mut c_char) -> c_int {
    let mtm = MainThreadMarker::new().expect("ios_app_main must run on the main thread");
    // Register the principal class before UIApplicationMain looks it up by name.
    let _: &'static AnyClass = AppDelegate::class();
    let delegate = ns_string!("WwnAppDelegate");
    UIApplication::main(None, Some(delegate), mtm);
}
