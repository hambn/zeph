//! Choosing the files that letters come from.

use super::{Fonts, Weight, os};
use crate::font::Font;
use sys::Map;
use std::collections::HashMap;
use std::path::{Path as FilePath, PathBuf};
use std::sync::Arc;

/// So many faces are open at once at most, the ones of the interface with them.
const MOST: usize = 40;

/// The font that draws emoji, to ask what is in it.
pub struct EmojiFont(Font);
impl EmojiFont {
    /// Whether it has this one as a single picture.
    pub fn has(&self, emoji: &str) -> bool {
        let ids: Vec<u16> = emoji.chars().filter(|c| *c != '\u{fe0f}').map(|c| self.0.glyph(c)).collect();
        self.0.joins(&ids)
    }
}

impl Fonts {
    /// `preferred` is a family name without spaces, tried before the built-in list.
    pub fn load(preferred: Option<&str>) -> Option<Fonts> {
        let files = files();
        let mut f = Fonts {
            faces: Vec::new(),
            slots: [0; 5],
            files,
            found: HashMap::new(),
            tried: Vec::new(),
            missing: Vec::new(),
            cache: HashMap::new(),
            pixels: Vec::new(),
            pictures: HashMap::new(),
            picture_bytes: 0,
            grow: 1.0,
            chosen: (preferred.map(String::from), false),
        };
        f.fill_slots().then_some(f)
    }

    /// Use another family, by its name in [`Fonts::families`], and heavier
    /// letters if wanted.
    pub fn choose(&mut self, family: Option<&str>, heavy: bool) {
        let to = (family.map(|f| f.replace(' ', "")), heavy);
        if self.chosen == to {
            return;
        }
        self.chosen = to;
        self.faces.clear();
        self.found.clear();
        self.tried.clear();
        self.missing.clear();
        self.cache.clear();
        self.pixels.clear();
        self.pictures.clear();
        self.picture_bytes = 0;
        if !self.fill_slots() {
            self.chosen = (None, false);
            self.fill_slots();
        }
    }

    /// The families that can write an interface, by name.
    pub fn families(&self) -> Vec<String> {
        let mut v = os::families(&self.files);
        v.sort();
        v.dedup();
        v
    }

    fn fill_slots(&mut self) -> bool {
        let f = self;
        let mut families: Vec<String> = Vec::new();
        if let Some(p) = f.chosen.0.clone() {
            families.extend(os::starts(&p, &f.files));
        }
        families.extend(os::FAMILIES.map(String::from));
        let mono: Vec<String> = os::MONO.map(String::from).to_vec();
        for (i, w) in Weight::ALL.into_iter().enumerate() {
            let w = match w {
                Weight::Light if f.chosen.1 => Weight::Regular,
                Weight::Regular if f.chosen.1 => Weight::Medium,
                w => w,
            };
            let Some(s) = f.load_weight(if w == Weight::Mono { &mono } else { &families }, w).or_else(|| f.slots.first().copied().filter(|_| i > 0)) else { return false };
            f.slots[i] = s;
        }
        true
    }

    fn load_weight(&mut self, families: &[String], w: Weight) -> Option<u8> {
        let (names, value): (&[&str], f32) = match w {
            Weight::Light => (os::LIGHT, 300.0),
            Weight::Regular | Weight::Mono => (os::REGULAR, 400.0),
            Weight::Medium => (os::MEDIUM, 500.0),
            Weight::Bold => (os::BOLD, 620.0),
        };
        for fam in families {
            let of: Vec<&PathBuf> = self.files.iter().filter(|p| stem(p).starts_with(fam.as_str()) && !stem(p).contains("Italic")).collect();
            if of.is_empty() {
                continue;
            }
            let exact = names.iter().find_map(|n| {
                of.iter().find(|p| {
                    let s = stem(p);
                    let rest = s[fam.len()..].trim_start_matches('-');
                    rest == *n || (*n == "Regular" && (rest.is_empty() || fam.ends_with('[')))
                })
            });
            let Some(path) = exact.map(|p| (*p).clone()) else { continue };
            if let Some(font) = open(&path, value) {
                // A variable font without its own medium file still has one inside.
                self.faces.push(font);
                return Some(self.faces.len() as u8 - 1);
            }
        }
        None
    }

    pub(super) fn slot(&self, w: Weight) -> u8 {
        self.slots[w as usize]
    }

    /// The face that can draw `c`, loading another one if none can yet.
    pub(super) fn face_for(&mut self, w: Weight, c: char) -> u8 {
        let s = self.slot(w);
        if self.faces[s as usize].glyph(c) != 0 {
            return s;
        }
        if let Some(f) = self.found.get(&c) {
            return *f;
        }
        let hit = (0..self.faces.len()).find(|&i| self.faces[i].glyph(c) != 0 && !self.faces[i].is_color()).or_else(|| self.load_for(c));
        let f = hit.map_or(s, |h| h as u8);
        self.found.insert(c, f);
        f
    }

    /// Load a font that has `c`: one known to look well for it, or else any.
    fn load_for(&mut self, c: char) -> Option<usize> {
        let n = c as u32;
        let names = os::for_script(n);
        let mut known: Vec<PathBuf> = names.iter().filter_map(|n| self.files.iter().find(|p| stem(p) == *n || (n.ends_with('[') && stem(p).starts_with(n)))).cloned().collect();
        // Emoji may also have the arrows and signs that other fonts lack.
        if n >= 0x1f000 || !matches!(n, 0x590..=0xe7f | 0xfb1d..=0xfeff) {
            let at = if n >= 0x1f000 { 0 } else { known.len() };
            known.splice(at..at, self.emoji_files().cloned());
        }
        for path in known {
            if self.tried.contains(&path) || self.faces.len() > MOST {
                continue;
            }
            self.tried.push(path.clone());
            let Some(font) = open(&path, 400.0) else { continue };
            self.faces.push(font);
            if self.faces.last()?.glyph(c) != 0 {
                return Some(self.faces.len() - 1);
            }
        }
        // Characters come in blocks: when no font has one, none is likely to
        // have its neighbours, and looking through hundreds takes a while.
        if self.faces.len() > MOST || self.missing.contains(&(n >> 8)) {
            return None;
        }
        let plain = |p: &&PathBuf| !["Italic", "Oblique", "Bold", "Black", "Light", "Thin", "Condensed", "Mono", "Serif"].iter().any(|w| stem(p).contains(w));
        let has = |p: &&PathBuf| Font::covers(p, c);
        let Some(path) = self.files.iter().filter(plain).find(has).or_else(|| self.files.iter().filter(|p| !plain(p)).find(has)) else {
            self.missing.push(n >> 8);
            return None;
        };
        self.faces.push(open(path, 400.0)?);
        Some(self.faces.len() - 1)
    }

    /// Fonts of emoji, the one we know best first.
    fn emoji_files(&self) -> impl Iterator<Item = &PathBuf> {
        let named = |p: &&PathBuf, exact: bool| {
            let s = stem(p);
            (s == os::EMOJI) == exact && [os::EMOJI, "Emoji", "JoyPixels"].iter().any(|n| s.contains(n))
        };
        self.files.iter().filter(move |p| named(p, true)).chain(self.files.iter().filter(move |p| named(p, false)))
    }

    /// What can say which emoji will be drawn in colour.
    pub fn emoji(&self) -> Option<EmojiFont> {
        self.emoji_files().filter_map(|p| open(p, 400.0)).find(Font::is_color).map(EmojiFont)
    }

    /// The face that draws emoji in colour. Other fonts may have plain ones.
    pub(super) fn emoji_face(&mut self) -> Option<u8> {
        if let Some(f) = self.faces.iter().position(Font::is_color) {
            return Some(f as u8);
        }
        let new: Vec<PathBuf> = self.emoji_files().filter(|p| !self.tried.contains(p)).cloned().collect();
        for p in new {
            self.tried.push(p.clone());
            if let Some(f) = open(&p, 400.0).filter(Font::is_color) {
                self.faces.push(f);
                return Some(self.faces.len() as u8 - 1);
            }
        }
        None
    }
}

/// All font files of the system.
pub fn files() -> Vec<PathBuf> {
    let mut v = Vec::new();
    os::font_dirs().iter().for_each(|d| walk(d, 0, &mut v));
    v
}

/// The name of a font's file, without its ending.
pub fn stem(p: &FilePath) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

fn open(p: &FilePath, weight: f32) -> Option<Font> {
    Font::new(Arc::new(Map::file(p).ok()?), weight)
}

fn walk(d: &FilePath, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(list) = std::fs::read_dir(d) else { return };
    for e in list.flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth < 6 {
                walk(&p, depth + 1, out);
            }
        } else if p.extension().is_some_and(|x| ["ttf", "ttc", "otf"].iter().any(|e| x.eq_ignore_ascii_case(e))) {
            out.push(p);
        }
    }
}
