//! PDF files: what is in them, who made them, and the words on their pages.
//!
//! Only as much of the format as that takes, and as it takes to draw a page,
//! which is done elsewhere.

mod file;
mod info;
mod lock;
mod names;
mod read;
#[cfg(test)]
mod tests;
mod unpack;
mod words;

pub use file::{File, Packed};
pub use info::info;
pub use names::letter;
pub use read::{Dict, Obj, Reader, hex, is_space};
pub use unpack::{Filter, pour, unpack};
pub use words::{letters, named, text};
