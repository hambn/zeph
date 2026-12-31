//! Everything the launcher knows, with no idea of how it is shown.

pub mod alike;
pub mod apps;
pub mod clips;
pub mod colors;
pub mod convert;
pub mod dict;
pub mod dirs;
pub mod emoji;
pub mod extend;
pub mod files;
pub mod folders;
pub mod icons;
pub mod json;
pub mod kinds;
pub mod library;
pub mod maths;
pub mod md5;
pub mod mime;
pub mod models;
pub mod net;
#[cfg_attr(windows, path = "windows/mod.rs")]
#[cfg_attr(not(windows), path = "linux/mod.rs")]
mod os;
#[cfg(windows)]
pub use os::shell;
pub mod pages;
pub mod panels;
pub mod room;
pub mod search;
pub mod settings;
pub mod sha256;
pub mod time;
pub mod usage;
pub mod web;
