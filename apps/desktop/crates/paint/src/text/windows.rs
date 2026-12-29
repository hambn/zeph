//! The fonts that Windows comes with, and where they are.

use super::faces::stem;
use crate::font::Font;
use std::path::PathBuf;

/// Families to use when present, best first: how their files' names start.
pub const FAMILIES: [&str; 5] = ["SegUIVar", "segoeui", "tahoma", "arial", "micross"];
pub const MONO: [&str; 4] = ["CascadiaMono", "CascadiaCode", "consola", "cour"];

/// How a file's name goes on for light, regular, medium and bold letters.
pub const LIGHT: &[&str] = &["l", "Light", "", "Regular"];
pub const REGULAR: &[&str] = &["", "Regular"];
pub const MEDIUM: &[&str] = &["Medium", "", "Regular"];
pub const BOLD: &[&str] = &["SemiBold", "b", "bd", "Bold", "", "Regular"];

/// The font of emoji that looks best.
pub const EMOJI: &str = "seguiemj";

/// Files that look well for a character, by the block it is in.
pub fn for_script(n: u32) -> &'static [&'static str] {
    match n {
        0x590..=0x6ff | 0x750..=0x77f | 0xfb1d..=0xfdff | 0xfe70..=0xfeff => &["segoeui", "tahoma", "SansSerifCollection"],
        0x900..=0xdff => &["Nirmala"],
        0xe00..=0xeff | 0x1780..=0x17ff => &["LeelawUI"],
        0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7ff => &["malgun"],
        0x3040..=0x30ff => &["YuGothR", "msgothic"],
        0x3000..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef => &["msyh", "msjh", "YuGothR", "malgun", "simsun"],
        0x1200..=0x139f | 0x2d80..=0x2ddf => &["ebrima"],
        0x2000..=0x2bff | 0x1f000..=0x1faff => &["segoeui", "seguisym"],
        _ => &["segoeui", "seguisym", "arial", "SansSerifCollection", "gadugi", "seguihis"],
    }
}

pub fn font_dirs() -> Vec<PathBuf> {
    let windows = std::env::var_os("SystemRoot").map_or("C:\\Windows".into(), PathBuf::from);
    let mut v = vec![windows.join("Fonts")];
    v.extend(std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Microsoft\\Windows\\Fonts")));
    v
}

/// How the names of a family's files start: like its regular one.
pub fn starts(family: &str, files: &[PathBuf]) -> Vec<String> {
    let of = files.iter().filter(|p| Font::family(p).is_some_and(|f| f.replace(' ', "") == family));
    of.map(|p| stem(p).trim_end_matches("Regular").trim_end_matches('-').to_string()).collect()
}

/// The families that can write an interface, by the names in their files.
pub fn families(files: &[PathBuf]) -> Vec<String> {
    let odd = ["Emoji", "Symbol", "MDL2", "Icons", "Awesome", "Historic", "Nerd", "Collection"];
    files.iter().filter_map(|p| Font::family(p)).filter(|n| !odd.iter().any(|w| n.contains(w))).collect()
}
