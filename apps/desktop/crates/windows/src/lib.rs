//! Windows as a desktop to run on, spoken to directly: its own libraries, and
//! nothing in between.
#![cfg(windows)]

pub mod client;
pub mod links;
mod services;
pub use services::processes::from_folder;
pub mod shortcuts;
pub mod system;
pub use client::{Client, Waker};
pub use system::Windows;
