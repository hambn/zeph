//! Fonts of the system, in place of those that a document only names.

use paint::font::Font;
use paint::text::{files, stem};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use sys::Map;

#[derive(Default)]
pub struct Library {
    files: OnceCell<Vec<PathBuf>>,
    open: RefCell<HashMap<PathBuf, Option<Rc<Font>>>>,
    /// Blocks of letters that no font has.
    missing: RefCell<Vec<u32>>,
}

/// What a font looks like.
#[derive(Clone, Copy, Default, Debug)]
pub struct Look {
    pub bold: bool,
    pub italic: bool,
    pub serif: bool,
    pub mono: bool,
}

const SANS: &[&str] = &["LiberationSans", "Arimo", "arial", "Helvetica", "DejaVuSans", "NotoSans"];
const SERIF: &[&str] = &["LiberationSerif", "Tinos", "times", "DejaVuSerif", "NotoSerif"];
const MONO: &[&str] = &["LiberationMono", "Cousine", "cour", "DejaVuSansMono", "NotoSansMono"];
/// Those that have the signs and letters that the others lack.
const MORE: &[&str] = &[
    "DejaVuSans",
    "NotoSansSymbols2-Regular",
    "NotoSansMath-Regular",
    "NotoSansSymbols-Regular",
    "seguisym",
    "segoeui",
    "NotoSans-Regular",
    "Vazirmatn-Regular",
    "NotoSansArabic-Regular",
    "NotoSansHebrew-Regular",
    "tahoma",
    "DroidSansFallbackFull",
    "simhei",
    "msgothic",
    "malgun",
    "simsunb",
];

impl Library {
    fn files(&self) -> &[PathBuf] {
        self.files.get_or_init(files)
    }

    fn open(&self, p: &PathBuf) -> Option<Rc<Font>> {
        let mut o = self.open.borrow_mut();
        o.entry(p.clone()).or_insert_with(|| Font::new(Arc::new(Map::file(p).ok()?), 400.0).filter(|f| !f.is_color()).map(Rc::new)).clone()
    }

    fn named(&self, name: &str) -> Option<Rc<Font>> {
        self.open(self.files().iter().find(|p| stem(p).eq_ignore_ascii_case(name))?)
    }

    /// The font itself, under its own name.
    pub fn very(&self, name: &str) -> Option<Rc<Font>> {
        let name = name.split_once('+').map_or(name, |n| n.1);
        let plain: String = name.chars().filter(|c| !matches!(c, ' ' | ',')).collect();
        self.named(&name.replace(',', "-").replace(' ', "")).or_else(|| self.named(&plain)).or_else(|| self.named(&format!("{plain}-Regular")))
    }

    pub fn find(&self, name: &str, mut look: Look) -> Option<Rc<Font>> {
        let name = name.split_once('+').map_or(name, |n| n.1);
        let small = name.to_ascii_lowercase();
        look.bold |= ["bold", "black", "heavy", "demi"].iter().any(|w| small.contains(w));
        look.italic |= ["italic", "oblique"].iter().any(|w| small.contains(w));
        look.mono |= ["mono", "courier", "consol", "typewriter"].iter().any(|w| small.contains(w));
        let sans = ["arial", "helvetica", "sans", "calibri", "verdana", "tahoma", "segoe"].iter().any(|w| small.contains(w));
        look.serif |= ["times", "serif", "roman", "georgia", "garamond", "book", "palatino", "cambria"].iter().any(|w| small.contains(w));
        look.serif &= !sans;
        if let Some(f) = self.very(name) {
            return Some(f);
        }
        let ends: &[&str] = match (look.bold, look.italic) {
            (false, false) => &["-Regular", ""],
            (true, false) => &["-Bold", "bd", "-Regular", ""],
            (false, true) => &["-Italic", "-Oblique", "i", "-Regular", ""],
            (true, true) => &["-BoldItalic", "-BoldOblique", "bi", "-Bold", "-Regular", ""],
        };
        let families = if look.mono {
            MONO
        } else if look.serif {
            SERIF
        } else {
            SANS
        };
        families.iter().chain(SANS).find_map(|f| ends.iter().find_map(|e| self.named(&format!("{f}{e}"))))
    }

    /// One that has a letter.
    pub fn having(&self, c: char) -> Option<Rc<Font>> {
        if let Some(f) = MORE.iter().filter_map(|n| self.named(n)).find(|f| f.glyph(c) != 0) {
            return Some(f);
        }
        // Any other one that was opened already, then all there are, those that
        // look plain first.
        let had = self.open.borrow().values().flatten().find(|f| f.glyph(c) != 0).cloned();
        let block = c as u32 >> 8;
        if had.is_some() || self.missing.borrow().contains(&block) {
            return had;
        }
        let odd = |p: &PathBuf| ["Italic", "Oblique", "Bold", "Black", "Light", "Thin", "Condensed", "Mono", "Serif"].iter().any(|w| stem(p).contains(w));
        let has = |p: &&PathBuf| Font::covers(p, c);
        let all = self.files();
        let hit = all.iter().filter(|p| !odd(p)).find(has).or_else(|| all.iter().filter(|p| odd(p)).find(has)).and_then(|p| self.open(p));
        if hit.is_none() {
            self.missing.borrow_mut().push(block);
        }
        hit
    }
}
