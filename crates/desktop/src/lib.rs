#![forbid(unsafe_code)]
//! Desktop services behind one interface: D-Bus portals on Linux, AppKit and
//! Carbon on macOS.
pub mod quick;
pub mod shortcuts;
#[cfg(not(target_os = "macos"))]
#[path = "linux/mod.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod system;
pub use system::{Watch, notify, request_keyboard};
