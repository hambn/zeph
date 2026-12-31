//! Drawing from nothing: pixels, shapes, glass, type and pictures.
//! Knows nothing about windows, launchers or the desktop.

pub mod bmp;
pub mod canvas;
pub mod changes;
mod fast;
pub mod font;
mod gif;
pub mod glass;
pub mod jpeg;
pub mod look;
pub mod moving;
pub mod path;
pub mod picture;
pub mod png;
pub mod shrink;
pub mod source;
pub mod svg;
pub mod text;
mod webp;
pub use canvas::{Canvas, Color, Fill, Rect, rect};
pub use picture::Picture;
pub use shrink::{Ask, Shrink};
