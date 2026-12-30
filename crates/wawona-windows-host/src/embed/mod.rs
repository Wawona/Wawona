//! Embed the Wawona compositor in another application's window.
//!
//! [Embedded::open] creates one WS_CHILD | WS_CLIPSIBLINGS presenter inside a
//! parent HWND, starts the Smithay core on its own thread, and presents the
//! session's oldest toplevel at the given [Area] with the host's existing
//! D3D11 or GDI present code. [Embedded::place] moves it, [Embedded::update]
//! applies a new [Session], and Drop closes it. Every refusal is an explicit
//! [Unavailable]. The lifecycle rules live in [model] and are tested on every
//! host; the Win32 presenter exists only on Windows.

pub mod input;
pub mod model;

#[cfg(windows)]
mod core;
#[cfg(windows)]
mod presenter;

pub use input::{InputStats, TextField};
pub use model::{Area, Change, Present, Retirement, Scale, Session, Unavailable};
#[cfg(windows)]
pub use presenter::{Embedded, Stats};
