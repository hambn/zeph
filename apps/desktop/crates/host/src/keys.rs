//! Keys that work anywhere on a desktop: what they are called, and what a
//! desktop has to do with them.

use crate::{Key, Mods};

/// A key with what is held along with it, the way Qt counts them.
pub type Code = i32;

pub const SHIFT: Code = 0x0200_0000;
pub const CTRL: Code = 0x0400_0000;
pub const ALT: Code = 0x0800_0000;
pub const META: Code = 0x1000_0000;
/// What is written on the key with the logo.
pub const LOGO: &str = if cfg!(windows) { "Win" } else { "Meta" };
/// The keys themselves, for shortcuts without any other.
pub const HELD: [(Code, Code, &str); 4] = [(META, 0x0100_0022, LOGO), (CTRL, 0x0100_0021, "Ctrl"), (ALT, 0x0100_0023, "Alt"), (SHIFT, 0x0100_0020, "Shift")];
/// Meta alone, which most desktops open their menu with.
pub const META_ALONE: Code = 0x0100_0022;

/// Code, what people call it, and what GTK does.
pub const NAMED: [(Code, &str, &str); 20] = [
    (0x20, "Space", "space"),
    (0x2b, "Plus", "plus"),
    (0x0100_0000, "Esc", "Escape"),
    (0x0100_0001, "Tab", "Tab"),
    (0x0100_0003, "Backspace", "BackSpace"),
    (0x0100_0004, "Enter", "Return"),
    (0x0100_0005, "Enter", "KP_Enter"),
    (0x0100_0006, "Insert", "Insert"),
    (0x0100_0007, "Delete", "Delete"),
    (0x0100_0009, "Print", "Print"),
    (0x0100_0010, "Home", "Home"),
    (0x0100_0011, "End", "End"),
    (0x0100_0012, "Left", "Left"),
    (0x0100_0013, "Up", "Up"),
    (0x0100_0014, "Right", "Right"),
    (0x0100_0015, "Down", "Down"),
    (0x0100_0016, "Page Up", "Page_Up"),
    (0x0100_0017, "Page Down", "Page_Down"),
    (0x0100_0055, "Menu", "Menu"),
    (0x0100_0092, "Search", "XF86Search"),
];
pub const MARKS: [(char, &str); 11] = [(',', "comma"), ('.', "period"), ('/', "slash"), (';', "semicolon"), ('\'', "apostrophe"), ('`', "grave"), ('-', "minus"), ('=', "equal"), ('[', "bracketleft"), (']', "bracketright"), ('\\', "backslash")];

pub fn split(c: Code) -> (Code, Code) {
    let m = SHIFT | CTRL | ALT | META;
    (c & m, c & !m)
}

/// As people write it: `Meta+Space`.
pub fn name(c: Code) -> String {
    let (held, key) = split(c);
    let mut v: Vec<String> = HELD.iter().filter(|h| held & h.0 != 0).map(|h| h.2.to_string()).collect();
    v.push(match key {
        k if HELD.iter().any(|h| h.1 == k) => HELD.iter().find(|h| h.1 == k).map_or("", |h| h.2).into(),
        k @ 0x0100_0030..=0x0100_0052 => format!("F{}", k - 0x0100_002f),
        k => match NAMED.iter().find(|n| n.0 == k) {
            Some(n) => n.1.into(),
            None => char::from_u32(k as u32).filter(|c| !c.is_control()).map_or("?".into(), |c| c.to_string()),
        },
    });
    v.join("+")
}

/// What someone wrote, such as `Super+Space`: capitals and the order make no
/// difference, and the key with the logo has many names.
pub fn parse(t: &str) -> Option<Code> {
    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let holds = |w: &str| match w.to_lowercase().as_str() {
        "meta" | "super" | "win" | "windows" | "logo" | "cmd" => Some(HELD[0]),
        "control" | "strg" => Some(HELD[1]),
        _ => HELD.iter().find(|h| is(h.2, w)).copied(),
    };
    let t = t.trim();
    // The plus is a key as well.
    let (rest, last) = match t.strip_suffix("++").or((t == "+").then_some("")) {
        Some(r) => (r, "Plus"),
        None => t.rsplit_once('+').unwrap_or(("", t)),
    };
    let mut held = 0;
    for w in rest.split('+').map(str::trim).filter(|w| !w.is_empty()) {
        held |= holds(w)?.0;
    }
    let last = last.trim();
    let mut signs = last.chars();
    let key = match (signs.next()?, signs.next()) {
        (c, None) if c.is_ascii_graphic() => c.to_ascii_uppercase() as Code,
        (c, None) => c.to_uppercase().next()? as Code,
        ('F' | 'f', _) if last[1..].parse::<Code>().is_ok_and(|n| (1..=35).contains(&n)) => 0x0100_002f + last[1..].parse::<Code>().ok()?,
        _ => match NAMED.iter().find(|n| is(n.1, last) || is(n.2, last)) {
            Some(n) => n.0,
            None if is(last, "Escape") => 0x0100_0000,
            None => holds(last)?.1,
        },
    };
    Some(held | key)
}

fn mods(m: Mods) -> Code {
    [(m.shift, SHIFT), (m.ctrl, CTRL), (m.alt, ALT), (m.logo, META)].iter().filter(|b| b.0).map(|b| b.1).sum()
}

/// What a key press is, with the Latin letter on the key.
pub fn code(key: Key, letter: char, m: Mods) -> Option<Code> {
    let k = match key {
        Key::Char(' ') => 0x20,
        Key::Char(_) if letter.is_ascii_graphic() => letter.to_ascii_uppercase() as Code,
        Key::Char(c) if c.is_ascii_graphic() => c.to_ascii_uppercase() as Code,
        Key::Enter => 0x0100_0004,
        Key::Tab => 0x0100_0001,
        Key::Escape => 0x0100_0000,
        Key::Backspace => 0x0100_0003,
        Key::Delete => 0x0100_0007,
        Key::Home => 0x0100_0010,
        Key::End => 0x0100_0011,
        Key::Left => 0x0100_0012,
        Key::Up => 0x0100_0013,
        Key::Right => 0x0100_0014,
        Key::Down => 0x0100_0015,
        Key::PageUp => 0x0100_0016,
        Key::PageDown => 0x0100_0017,
        Key::Menu => 0x0100_0055,
        Key::F(n @ 1..=35) => 0x0100_002f + n as Code,
        _ => return None,
    };
    Some(mods(m) | k)
}

/// The same for keys that are otherwise only held, such as Meta and Ctrl. One
/// of them alone does nothing sensible, except Meta.
pub fn held(m: Mods) -> Option<Code> {
    let all = mods(m);
    if all == META {
        return Some(META_ALONE);
    }
    // Meta is always the one that is held, so that both orders give the same.
    let last = HELD.iter().rev().find(|h| all & h.0 != 0)?;
    let rest = all & !last.0;
    (rest != 0).then_some(rest | last.1)
}

/// Whether it is nothing but keys that are otherwise held.
pub fn only_held(c: Code) -> bool {
    HELD.iter().any(|h| h.1 == split(c).1)
}

/// Whether typing would set it off all the time.
pub fn in_the_way(c: Code) -> bool {
    let (held, key) = split(c);
    held & !SHIFT == 0 && key != META_ALONE && !(0x0100_0030..=0x0100_0052).contains(&key)
}

/// Something a key can set off: the program and the action, each by the name
/// the service knows and the one people do.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Action {
    pub program: String,
    pub action: String,
    pub program_name: String,
    pub action_name: String,
}

impl Action {
    /// What to call it: a program that is opened, or what happens in one.
    pub fn title(&self) -> &str {
        if self.action == "_launch" || self.action_name.is_empty() { &self.program_name } else { &self.action_name }
    }
}

/// Where a desktop keeps its shortcuts.
pub trait Shortcuts {
    /// What the desktop is called.
    fn desktop(&self) -> &'static str;
    /// Whether a key can be Meta alone, or Meta and Ctrl.
    fn takes_held(&self) -> bool {
        false
    }

    fn keys(&mut self, a: &Action) -> Vec<Code>;
    /// Who has this key now, where the desktop can say.
    fn owner(&mut self, _c: Code) -> Option<Action> {
        None
    }

    /// Give an action these keys, and no others. They must be free. `run` is
    /// the command it stands for.
    fn set(&mut self, a: &Action, keys: &[Code], run: &str) -> Result<(), String>;
    /// Let the desktop forget an action that is gone.
    fn forget(&mut self, a: &Action) {
        let _ = self.set(a, &[], "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_keys() {
        assert_eq!(name(285212705), format!("{LOGO}+Ctrl"));
        assert_eq!(name(134217760), "Alt+Space");
        assert_eq!(name(16777362), "Search");
        assert_eq!(name(150994993), "Alt+F2");
        assert_eq!(name(META_ALONE), LOGO);
        let m = |ctrl, alt, logo| Mods { ctrl, alt, logo, shift: false };
        assert_eq!(held(m(true, false, true)), Some(285212705));
        assert_eq!(held(m(false, false, true)), Some(META_ALONE));
        assert_eq!(held(m(true, false, false)), None);
        assert_eq!(code(Key::Char('ش'), 'a', m(false, false, true)).map(name), Some(format!("{LOGO}+A")));
        assert_eq!(code(Key::F(2), '\0', m(false, true, false)), Some(150994993));
        for c in [285212705, 134217760, 16777362, 150994993, META_ALONE, META | 0x2b, CTRL | SHIFT | 0x41, ALT | 0x2c] {
            assert_eq!(parse(&name(c)), Some(c), "{}", name(c));
        }
        assert_eq!((parse("super + space"), parse("win+E"), parse("Ctrl++")), (Some(META | 0x20), Some(META | 0x45), Some(CTRL | 0x2b)));
        assert_eq!((parse(""), parse("Hyper+X"), parse("Ctrl+nothing"), parse("F99")), (None, None, None, None));
        assert!(in_the_way(0x41) && !in_the_way(META | 0x20) && !in_the_way(META_ALONE));
    }
}
