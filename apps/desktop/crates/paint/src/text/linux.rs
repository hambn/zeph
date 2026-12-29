//! The fonts that Linux desktops come with, and where they are.

use super::faces::stem;
use std::path::PathBuf;

/// Families to use when present, best first: how their files' names start.
pub const FAMILIES: [&str; 12] = [
    "InterVariable", "Inter[", "Inter-", "AdwaitaSans-", "SF-Pro-Text-", "NotoSans-", "NotoSans[", "Ubuntu[", "Ubuntu-",
    "Roboto-", "DejaVuSans", "LiberationSans-",
];
pub const MONO: [&str; 8] = [
    "JetBrainsMono-", "JetBrainsMono[", "AdwaitaMono-", "NotoSansMono-", "NotoSansMono[", "DejaVuSansMono", "LiberationMono-", "UbuntuMono",
];

/// How a file's name goes on for light, regular, medium and bold letters.
pub const LIGHT: &[&str] = &["Light", "Regular", ""];
pub const REGULAR: &[&str] = &["Regular", "Book", ""];
pub const MEDIUM: &[&str] = &["Medium", "SemiBold", "Bold", "Regular"];
pub const BOLD: &[&str] = &["SemiBold", "Bold", "Medium", "Regular"];

/// The font of emoji that looks best.
pub const EMOJI: &str = "NotoColorEmoji";

/// Files that look well for a character, by the block it is in.
pub fn for_script(n: u32) -> &'static [&'static str] {
    match n {
        0x590..=0x5ff => &["NotoSansHebrew-Regular", "NotoSansHebrew[", "DejaVuSans"],
        0x600..=0x6ff | 0x750..=0x77f | 0xfb50..=0xfdff | 0xfe70..=0xfeff => &["Vazirmatn-Regular", "Vazirmatn[", "NotoSansArabicUI-Regular", "NotoSansArabic-Regular", "NotoSansArabic[", "DejaVuSans"],
        0x900..=0x97f => &["NotoSansDevanagari-Regular", "NotoSansDevanagari["],
        0xe00..=0xe7f => &["NotoSansThai-Regular", "NotoSansThai["],
        0x1f000..=0x1faff => &["NotoSansSymbols2-Regular"],
        _ => &["NotoSans-Regular", "NotoSansMath-Regular", "NotoSansSymbols-Regular", "NotoSansSymbols2-Regular", "DejaVuSans", "DroidSansFallbackFull"],
    }
}

pub fn font_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(h) = std::env::home_dir() {
        v.push(h.join(".local/share/fonts"));
        v.push(h.join(".fonts"));
    }
    v.extend(["/usr/share/fonts", "/usr/local/share/fonts", "/run/current-system/sw/share/X11/fonts"].map(PathBuf::from));
    v
}

/// How the names of a family's files start.
pub fn starts(family: &str, _: &[PathBuf]) -> Vec<String> {
    vec![format!("{family}["), format!("{family}-"), family.to_string()]
}

/// The families that can write an interface, by the names of their files.
pub fn families(files: &[PathBuf]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for p in files {
        let s = stem(p);
        let end = s.find(['-', '[']).unwrap_or(s.len());
        let (name, rest) = (&s[..end], s[end..].trim_start_matches('-'));
        let other = name.starts_with("Noto") && !matches!(name, "NotoSans" | "NotoSerif" | "NotoSansMono" | "NotoSansDisplay" | "NotoSerifDisplay");
        let odd = ["Emoji", "Symbol", "Math", "Icons", "Awesome", "Barcode", "Condensed", "CJK", "Nerd", "Italic", "Bold"].iter().any(|w| name.contains(w));
        let plain = rest == "Regular" || rest == "Book" || rest.starts_with('[') || (rest.is_empty() && !name.contains(' ')) || name.ends_with("Variable");
        if other || odd || !plain || name.len() < 3 || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        // DejaVuSans is easier to read as DejaVu Sans.
        let mut pretty = String::new();
        let mut last = ' ';
        for c in name.chars() {
            if c.is_ascii_uppercase() && last.is_ascii_lowercase() && !pretty.ends_with("De") && !pretty.ends_with("De ja") {
                pretty.push(' ');
            }
            pretty.push(c);
            last = c;
        }
        v.push(pretty);
    }
    v
}
