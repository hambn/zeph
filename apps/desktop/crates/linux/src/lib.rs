//! Linux desktops, spoken to directly: Wayland and D-Bus over their sockets.
#![cfg(target_os = "linux")]

pub mod bus;
pub mod client;
pub mod desktops;
pub mod keys;
pub mod services;
pub mod system;
pub mod windows;
pub mod wire;
pub use client::{Client, Waker};
pub use system::Linux;
