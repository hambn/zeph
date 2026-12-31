//! Lines of text: choosing faces, spacing, sharpening and drawing.

pub mod arabic;
mod draw;
mod faces;
mod layout;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(not(windows), path = "linux.rs")]
mod os;
pub use faces::{EmojiFont, files, stem};
pub use os::font_dirs;

use crate::canvas::Color;
use crate::font::Font;
use crate::font::color::Colored;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Weight {
    Light,
    Regular,
    Medium,
    Bold,
    Mono,
}

impl Weight {
    const ALL: [Weight; 5] = [Weight::Light, Weight::Regular, Weight::Medium, Weight::Bold, Weight::Mono];
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub weight: Weight,
    pub color: Color,
}

pub fn style(size: f32, weight: Weight, color: Color) -> Style {
    Style { size, weight, color }
}

struct Glyph {
    x: i32,
    y: i32,
    w: u16,
    h: u16,
    at: u32,
}

#[derive(Clone, Copy)]
pub struct Placed {
    face: u8,
    glyph: u16,
    /// Left edge in device pixels, and the byte this came from.
    pub x: f32,
    pub byte: usize,
}

#[derive(Default, Clone)]
pub struct Line {
    pub glyphs: Vec<Placed>,
    /// In device pixels.
    pub width: f32,
}

pub struct Fonts {
    faces: Vec<Font>,
    slots: [u8; 5],
    files: Vec<PathBuf>,
    /// Characters no loaded face had, and the face found for them.
    found: HashMap<char, u8>,
    tried: Vec<PathBuf>,
    /// Blocks of 256 characters with one that no font has.
    missing: Vec<u32>,
    cache: HashMap<u64, Glyph>,
    pixels: Vec<u8>,
    pictures: HashMap<u64, Colored>,
    picture_bytes: usize,
    /// Multiplies every size.
    pub grow: f32,
    chosen: (Option<String>, bool),
}

impl Fonts {
    pub fn ascent(&self, size: f32, weight: Weight) -> f32 {
        let f = &self.faces[self.slot(weight) as usize];
        f.ascent / f.units * size * self.grow
    }

    /// Height of a capital letter, for centring text on what it sits beside.
    pub fn cap(&self, size: f32, weight: Weight) -> f32 {
        let f = &self.faces[self.slot(weight) as usize];
        f.zones[2].0 / f.units * size * self.grow
    }

    /// Memory the drawn letters take.
    pub fn bytes(&self) -> usize {
        self.pixels.capacity() + self.picture_bytes + self.cache.capacity() * size_of::<(u64, Glyph)>()
    }

    /// Free what can be made again.
    pub fn release(&mut self) {
        self.cache = HashMap::new();
        self.pixels = Vec::new();
        self.pictures = HashMap::new();
        self.picture_bytes = 0;
        for f in &self.faces {
            f.forget_pages();
        }
    }
}
