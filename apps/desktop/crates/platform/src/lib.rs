//! The systems Zeph runs on, a folder for each. Every one of them fills the
//! interfaces in `host`, and only the one it is built for is compiled.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(windows)]
pub mod windows;

#[cfg(target_os="linux")]
pub use linux::capture;
#[cfg(windows)]
pub use windows::capture;
