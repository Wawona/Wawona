---
name: rust-perf-compositor
description: Enforces low-latency frame pacing, zero-allocation hot paths, and lock-free concurrency for the Wawona compositor. Use when editing render loops, damage tracking, Wayland protocol dispatch, or input handling.
---

# Compositor Performance & Frame Pacing Rules
- **Zero Hot-Path Allocations:** Never allocate (`Vec::new`, `String`, `Box`, `format!`) inside `render`, `frame_callback`, `surface_commit`, or pointer/keyboard event handlers. Reuse pre-allocated buffers or stack-backed collections (`SmallVec`).
- **Lock Discipline:** Never hold a `Mutex` or `RwLock` across `.await` points, GPU command buffer submission, or FFI UI callbacks. Prefer message passing (`crossbeam-channel` / `flume`) or atomic state snapshots.
- **Data-Oriented Layout:** Keep hot compositor surface/output metadata compact and cache-friendly; avoid deeply nested `Arc<RwLock<T>>` graphs.
