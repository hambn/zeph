//! Every emoji, with the words people look for them by.
//!
//! A list from Unicode's emoji-test.txt and CLDR's English annotations is
//! built in. What the system knows beyond it is added, so new emoji come with
//! the system's updates, and what its font cannot draw is left out.

use crate::search::fold;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub struct Emoji {
    pub text: &'static str,
    pub name: &'static str,
    pub words: &'static str,
    pub group: u8,
    /// Whether it comes in skin tones.
    pub tones: bool,
}

pub struct Set {
    pub groups: Vec<&'static str>,
    pub all: Vec<Emoji>,
}

/// One entry of the system's own list, which is in Unicode's order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Known {
    pub text: String,
    pub name: String,
    pub words: String,
    /// Its place among [`Set::groups`].
    pub group: u8,
}

/// Every emoji there is to use. The first call lets `fit` make the built-in
/// list fit this system, and that stays.
pub fn set(fit: impl FnOnce(&mut Set)) -> &'static Set {
    static SET: OnceLock<Set> = OnceLock::new();
    SET.get_or_init(|| {
        let mut s = built_in();
        fit(&mut s);
        s
    })
}

fn built_in() -> Set {
    let mut s = Set { groups: Vec::new(), all: Vec::with_capacity(2000) };
    for l in include_str!("../data/emoji.txt").lines() {
        let mut p = l.split('\t');
        match (p.next(), p.next(), p.next()) {
            (Some(text), Some(name), Some(w)) => s.all.push(Emoji { text, name, words: w.trim_start_matches('+'), group: s.groups.len() as u8 - 1, tones: w.starts_with('+') }),
            (Some(g), None, _) => s.groups.push(g.trim_start_matches('#')),
            _ => {}
        }
    }
    s
}

/// Without the sign that only asks for colour, which lists disagree about.
fn bare(text: &str) -> String {
    text.replace('\u{fe0f}', "")
}

fn is_tone(c: char) -> bool {
    ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}

impl Set {
    /// Take in what is new, each after the one it follows in the system's list.
    pub fn add(&mut self, known: Vec<Known>) {
        let place: HashMap<String, usize> = self.all.iter().enumerate().map(|(i, e)| (bare(e.text), i)).collect();
        let mut toned = HashSet::new();
        // By the place they go after.
        let mut new: Vec<(usize, Known)> = Vec::new();
        let mut last = None;
        for k in known {
            let b = bare(&k.text);
            if b.contains(is_tone) {
                // Only a tone right after the first character is one we can set.
                if b.chars().position(is_tone) == Some(1) {
                    toned.insert(b.replace(is_tone, ""));
                }
            } else if let Some(&i) = place.get(&b) {
                last = Some(i);
            } else if !k.name.is_empty() {
                let near = last.filter(|&i| self.all[i].group == k.group);
                if let Some(i) = near.or_else(|| self.all.iter().rposition(|e| e.group == k.group)) {
                    new.push((i, k));
                }
            }
        }
        // From the end, so that the places before stay true.
        new.sort_by_key(|n| n.0);
        for (i, k) in new.into_iter().rev() {
            let tones = toned.contains(&bare(&k.text));
            let keep = |s: String| -> &'static str { s.leak() };
            self.all.insert(i + 1, Emoji { text: keep(k.text), name: keep(k.name), words: keep(k.words), group: k.group, tones });
        }
    }

    /// The emoji that fit some words, best first, as places in the set.
    pub fn find(&self, q: &str, limit: usize) -> Vec<u16> {
        let q = fold(q);
        let want: Vec<&str> = q.split_whitespace().collect();
        if want.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(i32, u16)> = Vec::new();
        for (i, e) in self.all.iter().enumerate() {
            let mut total = 0;
            for w in &want {
                let best = |text: &str, full: i32, start: i32| text.split([' ', '-', ':', ',']).map(|t| if t.eq_ignore_ascii_case(w) { full } else if t.len() > w.len() && t.is_char_boundary(w.len()) && t[..w.len()].eq_ignore_ascii_case(w) { start } else { 0 }).max().unwrap_or(0);
                let s = best(e.name, 100, 60).max(best(e.words, 70, 35));
                if s == 0 {
                    total = 0;
                    break;
                }
                total += s;
            }
            if total > 0 {
                if e.name.eq_ignore_ascii_case(&q) {
                    total += 200;
                }
                // Short names are nearer to what was typed.
                hits.push((total * 100 - e.name.len() as i32, i as u16));
            }
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        hits.into_iter().take(limit).map(|h| h.1).collect()
    }
}

pub const TONES: [&str; 6] = ["Default", "Light", "Medium light", "Medium", "Medium dark", "Dark"];

impl Emoji {
    /// The emoji in a skin tone, 0 being the usual yellow.
    pub fn toned(&self, tone: usize) -> String {
        match (self.tones, tone) {
            (true, 1..=5) => {
                let t = char::from_u32(0x1f3fa + tone as u32).unwrap_or(' ');
                let mut c = self.text.chars();
                let mut s: String = c.next().into_iter().collect();
                s.push(t);
                // The tone stands in for the selector that asks for colour.
                s.extend(c.enumerate().filter(|(i, c)| *i > 0 || *c != '\u{fe0f}').map(|x| x.1));
                s
            }
            _ => self.text.into(),
        }
    }

    pub fn codes(&self) -> String {
        self.text.chars().filter(|c| *c != '\u{fe0f}').map(|c| format!("U+{:04X}", c as u32)).collect::<Vec<_>>().join(" ")
    }

    pub fn title(&self) -> String {
        let mut c = self.name.chars();
        c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds() {
        let s = built_in();
        assert_eq!(s.groups.len(), 9);
        assert!(s.all.len() > 1800);
        let first = |q: &str| s.all[s.find(q, 1)[0] as usize].text;
        assert_eq!(first("rocket"), "🚀");
        assert_eq!(first("thumbs up"), "👍");
        assert_eq!(first("grinning face"), "😀");
        assert_eq!(first("pizza"), "🍕");
        let up = s.all.iter().find(|e| e.name == "thumbs up").unwrap();
        assert_eq!(up.toned(3), "👍🏽");
        assert_eq!(s.all.iter().find(|e| e.name == "man running").unwrap().toned(1), "🏃🏻‍♂️");
        assert!(s.find("zzzz", 9).is_empty());
    }

    #[test]
    fn takes_in_what_is_new() {
        let k = |text: &str, name: &str, group| Known { text: text.into(), name: name.into(), words: "test".into(), group };
        let mut s = built_in();
        let n = s.all.len();
        // The first two are known, one of them written without its sign.
        s.add(vec![k("😀", "grinning face", 0), k("☺", "smiling face", 0), k("A", "a new face", 0), k("B", "another", 0), k("C", "a new person", 1), k("C🏽", "a new person: medium", 1), k("D", "of no group", 40)]);
        assert_eq!(s.all.len(), n + 3);
        let at = |t: &str| s.all.iter().position(|e| e.text == t).unwrap();
        assert_eq!((at("A"), at("B")), (at("☺️") + 1, at("☺️") + 2));
        assert_eq!(s.all[at("C") + 1].group, 2);
        assert!(s.all[at("C")].tones && !s.all[at("A")].tones);
        assert_eq!(s.find("another test", 1), [at("B") as u16]);
    }
}
