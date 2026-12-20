//! Per-OS glue: window chrome, opacity, global hotkeys, and launching the `agy` server.
//! Both backends expose the same functions, so `main.rs` stays platform-neutral.

#[derive(Default, Clone, Copy)]
#[repr(C)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod linux;
#[cfg(unix)]
pub use linux::*;
