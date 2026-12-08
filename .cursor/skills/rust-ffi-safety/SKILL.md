---
name: rust-ffi-safety
description: Enforces strict memory safety, lifetime bounds, and C-ABI / GPU FFI hygiene across platform layers. Use when editing WWNCore*, Metal host glue in Exact, Win32, or C-ABI bridge code.
---

# FFI & Platform Layer Safety Rules
- **Mandatory Safety Comments:** Every `unsafe` block and `unsafe fn` must have a preceding `// SAFETY:` comment explaining the exact invariant guaranteed by the caller or OS API.
- **No objc2 in Wawona:** Apple UIKit/AppKit/Metal paint lives in Exact hosts. Product crate FFI is `WWNCore*` / UniFFI. Do not reintroduce `objc2` autorelease pools here.
- **Opaque Handles & Drop Guards:** Wrap raw OS/GPU pointers in RAII structs implementing `Drop` so resources are deterministically released on error paths.
