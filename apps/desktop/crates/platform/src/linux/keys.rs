//! Reads the keyboard map the compositor sends (xkb text format) and turns key
//! codes into characters.

use host::{Key, Mods};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Sym {
    None,
    Char(char),
    Dead(char),
    Key(Key),
}

struct Entry {
    /// For each layout: the type's index and the symbols of each level.
    groups: Vec<(usize, Vec<Sym>)>,
    repeats: bool,
}

struct Kind {
    mask: u32,
    maps: Vec<(u32, usize)>,
}

#[derive(Default)]
pub struct Keymap {
    kinds: Vec<Kind>,
    keys: HashMap<u32, Entry>,
}

const SHIFT: u32 = 1;
const LOCK: u32 = 2;
const CONTROL: u32 = 4;
const ALT: u32 = 8;
const NUM: u32 = 16;
const LEVEL5: u32 = 32;
const LOGO: u32 = 64;
const LEVEL3: u32 = 128;

#[derive(Clone, Copy, Default)]
pub struct State {
    pub mods: u32,
    pub group: u32,
}

impl State {
    pub fn mods(&self) -> Mods {
        Mods { ctrl: self.mods & CONTROL != 0, shift: self.mods & SHIFT != 0, alt: self.mods & ALT != 0, logo: self.mods & LOGO != 0 }
    }
}

fn modifiers(s: &str) -> u32 {
    s.split('+')
        .map(|m| match m.trim() {
            "Shift" => SHIFT,
            "Lock" => LOCK,
            "Control" => CONTROL,
            "Alt" | "Mod1" | "Meta" => ALT,
            "NumLock" | "Mod2" => NUM,
            "Mod3" | "LevelFive" => LEVEL5,
            "Mod4" | "Super" => LOGO,
            "Mod5" | "LevelThree" => LEVEL3,
            "none" | "" => 0,
            _ => 1 << 31, // never held
        })
        .fold(0, |a, b| a | b)
}

/// The part of the text inside the braces that follow `head`.
fn section<'a>(t: &'a str, head: &str) -> &'a str {
    let Some(i) = t.find(head) else { return "" };
    let Some(o) = t[i..].find('{') else { return "" };
    inside(&t[i + o..]).0
}

/// `t` starts at an opening brace: its contents, and what comes after.
fn inside(t: &str) -> (&str, &str) {
    let mut depth = 0;
    let mut quoted = false;
    for (i, c) in t.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '{' if !quoted => depth += 1,
            '}' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return (&t[1..i], &t[i + 1..]);
                }
            }
            _ => {}
        }
    }
    (t.get(1..).unwrap_or(""), "")
}

impl Keymap {
    pub fn parse(text: &str) -> Keymap {
        let named: HashMap<&str, char> = include_str!("../../data/keysyms.txt")
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter_map(|(n, h)| Some((n, char::from_u32(u32::from_str_radix(h.split(' ').next()?, 16).ok()?)?)))
            .collect();
        // Some compositors write the keys' numbers instead of their names.
        let mut numbered: HashMap<u32, char> = HashMap::new();
        for l in include_str!("../../data/keysyms.txt").lines() {
            let mut p = l.split(' ').skip(1).map(|h| u32::from_str_radix(h, 16).unwrap_or(0));
            if let (Some(c), Some(n)) = (p.next().and_then(char::from_u32), p.next()) {
                numbered.entry(n).or_insert(c);
            }
        }
        let mut codes: HashMap<&str, u32> = HashMap::new();
        for l in section(text, "xkb_keycodes").split(';') {
            let Some((a, b)) = l.split_once('=') else { continue };
            let (a, b) = (a.trim(), b.trim());
            if let Some(a) = a.strip_prefix("alias") {
                if let Some(c) = codes.get(b).copied() {
                    codes.insert(a.trim(), c);
                }
            } else if a.starts_with('<') {
                if let Ok(c) = b.parse() {
                    codes.insert(a, c);
                }
            }
        }
        let mut kinds: Vec<Kind> = Vec::new();
        let mut names: HashMap<&str, usize> = HashMap::new();
        let mut rest = section(text, "xkb_types");
        while let Some(i) = rest.find("type \"") {
            let t = &rest[i + 6..];
            let Some(q) = t.find('"') else { break };
            let Some(o) = t.find('{') else { break };
            let (body, after) = inside(&t[o..]);
            let mut k = Kind { mask: 0, maps: Vec::new() };
            for l in body.split(';') {
                let Some((a, b)) = l.split_once('=') else { continue };
                let a = a.trim();
                if a == "modifiers" {
                    k.mask = modifiers(b);
                } else if let Some(m) = a.strip_prefix("map[") {
                    let level = b.trim().trim_start_matches("Level").parse::<usize>().unwrap_or(1);
                    k.maps.push((modifiers(m.trim_end_matches(']')), level - 1));
                }
            }
            names.insert(&t[..q], kinds.len());
            kinds.push(k);
            rest = after;
        }
        let kind = |n: &str| names.get(n).copied();
        let mut keys = HashMap::new();
        let mut rest = section(text, "xkb_symbols");
        while let Some(i) = rest.find("key <") {
            let t = &rest[i + 4..];
            let Some(o) = t.find('{') else { break };
            let name = t[..o].trim();
            let (body, after) = inside(&t[o..]);
            rest = after;
            let Some(&code) = codes.get(name) else { continue };
            let mut all: Option<usize> = None;
            let mut by_group: HashMap<usize, usize> = HashMap::new();
            for (at, _) in body.match_indices("type") {
                let p = &body[at + 4..];
                let v = p.split('"').nth(1).and_then(kind);
                match p.strip_prefix('[').and_then(|p| p.split(']').next()?.trim().parse::<usize>().ok()) {
                    Some(g) => {
                        v.map(|v| by_group.insert(g, v));
                    }
                    None => all = v,
                }
            }
            let mut groups = Vec::new();
            let mut p = body;
            // Every bracket that opens after "=", "," or the start holds symbols.
            while let Some(o) = p.find('[') {
                let before = p[..o].trim_end();
                let Some(e) = p[o..].find(']') else { break };
                let inner = &p[o + 1..o + e];
                p = &p[o + e + 1..];
                let last = before.chars().last();
                if !(last.is_none() || last == Some('=') || last == Some(',')) || before.ends_with("actions") {
                    continue;
                }
                let syms: Vec<Sym> = inner.split(',').map(|s| symbol(s.trim().trim_matches(['{', '}']).split_whitespace().next().unwrap_or(""), &named, &numbered)).collect();
                let g = groups.len() + 1;
                let k = by_group.get(&g).copied().or(all).or_else(|| {
                    let letter = |i: usize| matches!(syms.get(i), Some(Sym::Char(c)) if c.is_alphabetic());
                    kind(match syms.len() {
                        0 | 1 => "ONE_LEVEL",
                        2 if inner.contains("KP_") || inner.contains("0xff9") || inner.contains("0xffb") => "KEYPAD",
                        2 if letter(0) && letter(1) => "ALPHABETIC",
                        2 => "TWO_LEVEL",
                        _ if letter(0) && letter(1) && letter(2) && letter(3) => "FOUR_LEVEL_ALPHABETIC",
                        _ if letter(0) && letter(1) => "FOUR_LEVEL_SEMIALPHABETIC",
                        _ => "FOUR_LEVEL",
                    })
                });
                groups.push((k.unwrap_or(0), syms));
            }
            let repeats = !body.contains("repeat= No") && !body.contains("repeat=No");
            keys.insert(code, Entry { groups, repeats });
        }
        Keymap { kinds, keys }
    }

    fn symbol(&self, code: u32, s: State, group: usize) -> Sym {
        let Some(e) = self.keys.get(&code) else { return Sym::None };
        if e.groups.is_empty() {
            return Sym::None;
        }
        let (k, syms) = &e.groups[group % e.groups.len()];
        let level = self.kinds.get(*k).map_or(0, |k| {
            let held = s.mods & k.mask;
            k.maps.iter().find(|m| m.0 == held).map_or(0, |m| m.1)
        });
        syms.get(level).or(syms.first()).copied().unwrap_or(Sym::None)
    }

    pub fn repeats(&self, code: u32) -> bool {
        self.keys.get(&code).is_some_and(|e| e.repeats)
    }

    /// The key pressed, its Latin letter, and whether it is a dead key.
    pub fn press(&self, code: u32, s: State) -> (Key, char, bool) {
        let sym = self.symbol(code, s, s.group as usize);
        let latin = (0..4)
            .find_map(|g| match self.symbol(code, State::default(), (s.group as usize + g) % 4) {
                Sym::Char(c) if c.is_ascii() => Some(c.to_ascii_lowercase()),
                _ => None,
            })
            .or_else(|| US.iter().find(|r| (r.0..r.0 + r.1.len() as u32).contains(&code)).map(|r| r.1.as_bytes()[(code - r.0) as usize] as char))
            .unwrap_or('\0');
        match sym {
            Sym::Char(c) => (Key::Char(c), latin, false),
            Sym::Dead(c) => (Key::Char(c), latin, true),
            Sym::Key(k) => (k, latin, false),
            Sym::None => (Key::Other, latin, false),
        }
    }
}

/// Letters by position, for layouts that have none of their own.
const US: [(u32, &str); 4] = [(10, "1234567890-="), (24, "qwertyuiop[]"), (38, "asdfghjkl;'`"), (51, "\\zxcvbnm,./")];

fn symbol(n: &str, named: &HashMap<&str, char>, numbered: &HashMap<u32, char>) -> Sym {
    if n.is_empty() || n == "NoSymbol" {
        return Sym::None;
    }
    if let Some(v) = n.strip_prefix("0x").and_then(|h| u32::from_str_radix(h, 16).ok()) {
        return by_number(v, numbered);
    }
    let mut it = n.chars();
    if let (Some(c), None) = (it.next(), it.next()) {
        return Sym::Char(c);
    }
    let key = match n {
        "Return" | "KP_Enter" | "ISO_Enter" => Key::Enter,
        "Tab" | "ISO_Left_Tab" | "KP_Tab" => Key::Tab,
        "Escape" => Key::Escape,
        "BackSpace" => Key::Backspace,
        "Delete" | "KP_Delete" => Key::Delete,
        "Left" | "KP_Left" => Key::Left,
        "Right" | "KP_Right" => Key::Right,
        "Up" | "KP_Up" => Key::Up,
        "Down" | "KP_Down" => Key::Down,
        "Home" | "KP_Home" => Key::Home,
        "End" | "KP_End" => Key::End,
        "Prior" | "Page_Up" | "KP_Prior" | "KP_Page_Up" => Key::PageUp,
        "Next" | "Page_Down" | "KP_Next" | "KP_Page_Down" => Key::PageDown,
        "Menu" => Key::Menu,
        _ => Key::Other,
    };
    if key != Key::Other {
        return Sym::Key(key);
    }
    if let Some(d) = n.strip_prefix("dead_") {
        return Sym::Dead(match d {
            "grave" => '`',
            "acute" => '´',
            "circumflex" => '^',
            "tilde" | "perispomeni" => '~',
            "diaeresis" => '¨',
            "cedilla" => '¸',
            "caron" => 'ˇ',
            "abovering" => '°',
            "macron" => '¯',
            _ => return Sym::None,
        });
    }
    if let Some(c) = named.get(n) {
        return Sym::Char(*c);
    }
    if let Some(k) = n.strip_prefix("KP_") {
        let mut it = k.chars();
        if let (Some(c), None) = (it.next(), it.next()) {
            return Sym::Char(c);
        }
        return match k {
            "Add" => Sym::Char('+'),
            "Subtract" => Sym::Char('-'),
            "Multiply" => Sym::Char('*'),
            "Divide" => Sym::Char('/'),
            "Decimal" => Sym::Char('.'),
            "Separator" => Sym::Char(','),
            "Equal" => Sym::Char('='),
            "Space" => Sym::Char(' '),
            _ => Sym::None,
        };
    }
    if let Some(f) = n.strip_prefix('F').and_then(|f| f.parse().ok()) {
        return Sym::Key(Key::F(f));
    }
    if let Some(c) = n.strip_prefix('U').and_then(|h| char::from_u32(u32::from_str_radix(h, 16).ok()?)) {
        return Sym::Char(c);
    }
    Sym::None
}

fn by_number(v: u32, numbered: &HashMap<u32, char>) -> Sym {
    Sym::Key(match v {
        0x20..=0x7e | 0xa0..=0xff => return char::from_u32(v).map_or(Sym::None, Sym::Char),
        0x0100_0100..=0x0110_ffff => return char::from_u32(v - 0x0100_0000).map_or(Sym::None, Sym::Char),
        0xff0d | 0xff8d | 0xfe34 => Key::Enter,
        0xff09 | 0xfe20 | 0xff89 => Key::Tab,
        0xff1b => Key::Escape,
        0xff08 => Key::Backspace,
        0xffff | 0xff9f => Key::Delete,
        0xff51 | 0xff96 => Key::Left,
        0xff52 | 0xff97 => Key::Up,
        0xff53 | 0xff98 => Key::Right,
        0xff54 | 0xff99 => Key::Down,
        0xff50 | 0xff95 => Key::Home,
        0xff57 | 0xff9c => Key::End,
        0xff55 | 0xff9a => Key::PageUp,
        0xff56 | 0xff9b => Key::PageDown,
        0xff67 => Key::Menu,
        0xffbe..=0xffd5 => Key::F((v - 0xffbd) as u8),
        // The number pad's characters sit 0xff80 above their own.
        0xff80 | 0xffaa..=0xffb9 | 0xffbd => return char::from_u32(v - 0xff80).map_or(Sym::None, |c| Sym::Char(if c == '\0' { ' ' } else { c })),
        0xfe50..=0xfe5b => {
            return match "`´^~¯˘˙¨°˝ˇ¸".chars().nth((v - 0xfe50) as usize) {
                Some(c) if !"˘˙˝".contains(c) => Sym::Dead(c),
                _ => Sym::None,
            };
        }
        _ => return numbered.get(&v).map_or(Sym::None, |c| Sym::Char(*c)),
    })
}

/// A dead key followed by a letter.
pub fn compose(dead: char, c: char) -> Option<char> {
    let (from, to) = match dead {
        '`' => ("aeiounAEIOUN", "àèìòùǹÀÈÌÒÙǸ"),
        '´' => ("aeiouycnszlrAEIOUYCNSZLR", "áéíóúýćńśźĺŕÁÉÍÓÚÝĆŃŚŹĹŔ"),
        '^' => ("aeiouhjswygcAEIOUHJSWYGC", "âêîôûĥĵŝŵŷĝĉÂÊÎÔÛĤĴŜŴŶĜĈ"),
        '~' => ("anoiuANOIU", "ãñõĩũÃÑÕĨŨ"),
        '¨' => ("aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
        '¸' => ("cstCST", "çşţÇŞŢ"),
        'ˇ' => ("cdenrstzCDENRSTZ", "čďěňřšťžČĎĚŇŘŠŤŽ"),
        '°' => ("auAU", "åůÅŮ"),
        '¯' => ("aeiouAEIOU", "āēīōūĀĒĪŌŪ"),
        _ => return None,
    };
    if c == ' ' {
        return Some(dead);
    }
    from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// KWin writes numbers where others write names.
    #[test]
    fn reads_numbers() {
        let mut names = HashMap::new();
        names.insert(0x5d6, 'ض');
        for (v, k) in [(0x66, Sym::Char('f')), (0xff1b, Sym::Key(Key::Escape)), (0xffbe, Sym::Key(Key::F(1))), (0xffb7, Sym::Char('7')), (0xffab, Sym::Char('+')), (0x5d6, Sym::Char('ض')), (0x10006af, Sym::Char('گ')), (0xfe51, Sym::Dead('´')), (0xffe1, Sym::None)] {
            assert_eq!(symbol(&format!("0x{v:x}"), &HashMap::new(), &names), k);
        }
    }

    #[test]
    fn reads_a_real_map() {
        let k = Keymap::parse(include_str!("../../data/test-keymap.txt"));
        let at = |mods, group| State { mods, group };
        assert_eq!(k.press(24, at(0, 0)).0, Key::Char('q'));
        assert_eq!(k.press(24, at(SHIFT, 0)).0, Key::Char('Q'));
        assert_eq!(k.press(24, at(LOCK, 0)).0, Key::Char('Q'));
        assert_eq!(k.press(24, at(LOCK | SHIFT, 0)).0, Key::Char('q'));
        assert_eq!(k.press(24, at(0, 1)), (Key::Char('ض'), 'q', false));
        assert_eq!(k.press(10, at(SHIFT, 0)).0, Key::Char('!'));
        assert_eq!(k.press(79, at(NUM, 0)).0, Key::Char('7'));
        assert_eq!(k.press(79, at(0, 0)).0, Key::Home);
        assert_eq!(k.press(36, at(0, 0)).0, Key::Enter);
        assert_eq!(k.press(65, at(0, 0)).0, Key::Char(' '));
        assert_eq!(k.press(67, at(0, 0)).0, Key::F(1));
        assert_eq!(k.press(111, at(0, 1)).0, Key::Up);
        assert!(k.repeats(24));
        assert_eq!(k.press(50, at(0, 0)).0, Key::Other);
        assert_eq!(compose('´', 'e'), Some('é'));
    }
}
