//! Finds text in images and reads it using detection and recognition models.

mod find;
mod line;
mod look;
mod signs;

pub use find::Found;
pub use line::{Gray, HIGH, Line};
pub use look::{Eyes, Reader, Seen};
