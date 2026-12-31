//! Finds the text in a picture and reads it, with networks that others trained:
//! one that finds lines, and one or more that read them.

mod find;
mod line;
mod look;
mod signs;

pub use line::{Gray, Line};
pub use look::{Eyes, Reader, Seen};
