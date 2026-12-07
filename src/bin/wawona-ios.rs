//! Local / TrollStore iOS binary entry. App Store CI uses `ios/shim.c` + `libwawona.a`.

fn main() {
    let args: Vec<std::ffi::CString> = std::env::args()
        .map(|a| std::ffi::CString::new(a).expect("argv"))
        .collect();
    let mut ptrs: Vec<*mut std::os::raw::c_char> = args
        .iter()
        .map(|s| s.as_ptr() as *mut std::os::raw::c_char)
        .collect();
    ptrs.push(std::ptr::null_mut());
    let code = wawona::platform::ios::ios_app_main(args.len() as i32, ptrs.as_mut_ptr());
    std::process::exit(code);
}
