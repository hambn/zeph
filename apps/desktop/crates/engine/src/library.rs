//! The user's own links and texts, each under a word.

use crate::settings::Settings;
use crate::{time, web};

#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub word: String,
    pub text: String,
}

/// How their keys begin in the settings.
pub const SAVED: &str = "saved.";

/// What versions up to 0.7.8 wrote: one `word = text` on each line, with `\n`
/// for a new line in a text.
pub(crate) fn read(t: &str) -> Vec<Kept> {
    let whole = |s: &str| {
        let mut out = String::with_capacity(s.len());
        let mut c = s.chars();
        while let Some(x) = c.next() {
            match (x, x == '\\') {
                (_, true) => match c.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('\\') => out.push('\\'),
                    Some(o) => out.extend(['\\', o]),
                    None => out.push('\\'),
                },
                (x, _) => out.push(x),
            }
        }
        out
    };
    let mut v: Vec<Kept> = t
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(w, t)| Kept { word: word(w), text: whole(t.strip_prefix(' ').unwrap_or(t)) })
        .filter(|k| !k.word.is_empty() && !k.text.is_empty())
        .collect();
    v.sort_by(|a, b| a.word.cmp(&b.word));
    v
}

/// As it is kept: one word in small letters.
pub fn word(s: &str) -> String {
    s.trim().to_lowercase().chars().filter(|c| !c.is_whitespace() && !matches!(c, '=' | '#')).collect()
}

pub fn load() -> Vec<Kept> {
    of(&Settings::load())
}

pub fn of(s: &Settings) -> Vec<Kept> {
    let mut v: Vec<Kept> = s.below(SAVED).map(|(w, t)| Kept { word: word(w), text: t.into() }).filter(|k| !k.word.is_empty() && !k.text.is_empty()).collect();
    v.sort_by(|a, b| a.word.cmp(&b.word));
    // Where two files have the same word the later one counts.
    v.reverse();
    v.dedup_by(|a, b| a.word == b.word);
    v.reverse();
    v
}

/// Keep a text under a word, in place of what was there, or with `None` drop it.
pub fn set(name: &str, text: Option<&str>) -> std::io::Result<()> {
    let name = word(name);
    if name.is_empty() {
        return Err(std::io::Error::other("it needs a word"));
    }
    let mut s = Settings::load();
    // Someone may have written it in large letters.
    let key = s.below(SAVED).find(|(w, _)| word(w) == name).map_or(name, |(w, _)| w.to_string());
    s.set(&format!("{SAVED}{key}"), text.map(str::trim_end));
    s.save()
}

impl Kept {
    pub fn link(&self) -> bool {
        ["https://", "http://"].iter().any(|s| self.text.starts_with(s)) && !self.text.contains(char::is_whitespace)
    }

    /// Whether it wants words to go with it.
    pub fn asks(&self) -> bool {
        self.text.contains("%s")
    }

    /// Ready to use: with these words in it, and today's date and the like.
    pub fn filled(&self, words: &str, copied: &str) -> String {
        if self.link() {
            return web::with(&self.text, words);
        }
        let now = time::Local::now();
        // In one pass, so that what is put in is not itself read again.
        let mut out = String::new();
        let mut rest = self.text.as_str();
        while let Some(i) = rest.find(['{', '%']) {
            out += &rest[..i];
            rest = &rest[i..];
            let known: [(&str, String); 5] = [("{date}", now.long()), ("{day}", now.iso()[..10].to_string()), ("{time}", now.clock()), ("{clipboard}", copied.to_string()), ("%s", words.to_string())];
            match known.iter().find(|k| rest.starts_with(k.0)) {
                Some((k, v)) => {
                    out += v;
                    rest = &rest[k.len()..];
                }
                None => {
                    out += &rest[..1];
                    rest = &rest[1..];
                }
            }
        }
        out + rest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_and_fills() {
        let v = vec![Kept { word: "a".into(), text: "one\\two\n\tthree = 3".into() }, Kept { word: "jira".into(), text: "https://x.org/find?q=%s".into() }];
        assert_eq!(read("jira = https://x.org/find?q=%s\n# no\na = one\\\\two\\n\\tthree = 3\n"), v);
        let mut s = Settings::default();
        v.iter().rev().for_each(|k| s.set(&format!("{SAVED}{}", k.word), Some(&k.text)));
        assert_eq!(of(&s), v);
        assert!(v[1].link() && v[1].asks() && !v[0].link());
        assert_eq!(v[1].filled("a b&c", ""), "https://x.org/find?q=a%20b%26c");
        assert_eq!(v[1].filled("", ""), "https://x.org");
        let k = Kept { word: "re".into(), text: "Dear %s, {clipboard} {x} 5%".into() };
        assert_eq!(k.filled("{time}", "%s"), "Dear {time}, %s {x} 5%");
        assert_eq!(word(" My Word=#"), "myword");
    }
}
