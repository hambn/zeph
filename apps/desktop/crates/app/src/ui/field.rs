//! One line of editable text.

use host::{Key, Mods};

#[derive(Default, Clone)]
#[derive(Debug)]
pub struct Field {
    pub text: String,
    /// Byte positions; the selection lies between them.
    pub at: usize,
    pub from: usize,
    /// The text and the caret before each change, and what was undone.
    past: Vec<(String, usize)>,
    ahead: Vec<(String, usize)>,
    /// The kind of the last change: letters typed in a row are undone together.
    run: Run,
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
enum Run {
    #[default]
    Other,
    Typing,
    Erasing,
}

/// How many changes can be taken back.
const PAST: usize = 64;
/// How many characters are taken at once.
pub const MOST: usize = 4000;

pub enum Edit {
    /// Not a key this field uses.
    No,
    Moved,
    Changed,
}

impl Field {
    pub fn set(&mut self, t: &str) {
        self.text = t.to_string();
        self.at = t.len();
        self.from = self.at;
        self.past.clear();
        self.ahead.clear();
        self.run = Run::Other;
    }

    pub fn range(&self) -> std::ops::Range<usize> {
        self.at.min(self.from)..self.at.max(self.from)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.range()]
    }

    pub fn at_end(&self) -> bool {
        self.at == self.text.len() && self.from == self.at
    }

    pub fn insert(&mut self, s: &str) {
        self.put(s, false);
    }

    /// The same, where the line breaks matter. They are shown as spaces.
    pub fn insert_lines(&mut self, s: &str) {
        self.put(s, true);
    }

    fn put(&mut self, s: &str, lines: bool) {
        let clean: String = s.chars().map(|c| if c == '\t' || (c == '\n' && !lines) { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).take(MOST).collect();
        let r = self.range();
        if clean.is_empty() && r.is_empty() {
            return;
        }
        let run = match clean.chars().count() {
            0 => Run::Erasing,
            1 if !clean.starts_with(' ') => Run::Typing,
            _ => Run::Other,
        };
        if run == Run::Other || run != self.run {
            if self.past.len() == PAST {
                self.past.remove(0);
            }
            self.past.push((self.text.clone(), r.end));
        }
        self.run = run;
        self.ahead.clear();
        self.at = r.start + clean.len();
        self.text.replace_range(r, &clean);
        self.from = self.at;
    }

    /// Take back the last change, or with `again` make it once more.
    pub fn undo(&mut self, again: bool) -> Edit {
        let (from, to) = if again { (&mut self.ahead, &mut self.past) } else { (&mut self.past, &mut self.ahead) };
        let Some((text, at)) = from.pop() else { return Edit::No };
        to.push((std::mem::replace(&mut self.text, text), self.at));
        (self.at, self.from) = (at, at);
        self.run = Run::Other;
        Edit::Changed
    }

    /// The place in the text nearest to `x`, where `width` says how wide a
    /// beginning of the text is.
    pub fn nearest(&self, x: f32, mut width: impl FnMut(&str) -> f32) -> usize {
        let t = &self.text;
        let stops: Vec<usize> = t.char_indices().map(|c| c.0).filter(|i| *i == 0 || !(joins(&t[*i..]) || t[..*i].ends_with('\u{200d}'))).chain([t.len()]).collect();
        let (mut low, mut high) = (0, stops.len() - 1);
        while low < high {
            let mid = (low + high) / 2;
            if (width(&t[..stops[mid]]) + width(&t[..stops[mid + 1]])) / 2.0 < x {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        stops[low]
    }

    fn step(&self, right: bool, word: bool) -> usize {
        let t = &self.text;
        if !right {
            let head = &t[..self.at];
            return if word {
                let h = head.trim_end();
                h.rfind(|c: char| !c.is_alphanumeric()).filter(|_| h.ends_with(char::is_alphanumeric)).map_or_else(
                    || if h.ends_with(char::is_alphanumeric) { 0 } else { h.trim_end_matches(|c: char| !c.is_alphanumeric()).len() },
                    |i| i + h[i..].chars().next().map_or(1, char::len_utf8),
                )
            } else {
                // An emoji can be several characters; step over it whole.
                let mut i = head.char_indices().next_back().map_or(0, |c| c.0);
                while i > 0 && (joins(&t[i..]) || t[..i].ends_with('\u{200d}')) {
                    i = t[..i].char_indices().next_back().map_or(0, |c| c.0);
                }
                i
            };
        }
        let tail = &t[self.at..];
        if word {
            let skip = tail.find(char::is_alphanumeric).unwrap_or(tail.len());
            return self.at + skip + tail[skip..].find(|c: char| !c.is_alphanumeric()).unwrap_or(tail.len() - skip);
        }
        let mut i = self.at + tail.chars().next().map_or(0, char::len_utf8);
        while i < t.len() && (joins(&t[i..]) || t[..i].ends_with('\u{200d}')) {
            i += t[i..].chars().next().map_or(1, char::len_utf8);
        }
        i
    }

    fn go(&mut self, to: usize, keep: bool) -> Edit {
        self.run = Run::Other;
        self.at = to;
        if !keep {
            self.from = to;
        }
        Edit::Moved
    }

    pub fn select_all(&mut self) {
        self.from = 0;
        self.at = self.text.len();
    }

    pub fn select_word(&mut self) {
        let t = &self.text;
        let edge = |c: char| !c.is_alphanumeric();
        self.from = t[..self.at].rfind(edge).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8));
        self.at += t[self.at..].find(edge).unwrap_or(t.len() - self.at);
    }

    pub fn key(&mut self, key: Key, mods: Mods) -> Edit {
        let has = self.at != self.from;
        match key {
            Key::Char(c) if !mods.ctrl && !mods.alt && !mods.logo => {
                self.insert(c.encode_utf8(&mut [0; 4]));
                Edit::Changed
            }
            Key::Left if has && !mods.shift => {
                let r = self.range();
                self.go(r.start, false)
            }
            Key::Right if has && !mods.shift => {
                let r = self.range();
                self.go(r.end, false)
            }
            Key::Left => self.go(self.step(false, mods.ctrl), mods.shift),
            Key::Right => self.go(self.step(true, mods.ctrl), mods.shift),
            Key::Home => self.go(0, mods.shift),
            Key::End => self.go(self.text.len(), mods.shift),
            Key::Backspace | Key::Delete => {
                if !has {
                    self.from = self.step(key == Key::Delete, mods.ctrl);
                }
                if self.at == self.from {
                    return Edit::No;
                }
                self.insert("");
                Edit::Changed
            }
            _ => Edit::No,
        }
    }
}

/// Whether this belongs to the character before it.
fn joins(s: &str) -> bool {
    s.chars().next().is_some_and(|c| matches!(c as u32, 0x200d | 0xfe0f | 0x20e3 | 0x300..=0x36f | 0x1f3fb..=0x1f3ff | 0x64b..=0x652))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits() {
        let mut f = Field::default();
        f.insert("hello big world");
        let ctrl = Mods { ctrl: true, ..Mods::default() };
        f.key(Key::Backspace, ctrl);
        assert_eq!(f.text, "hello big ");
        f.key(Key::Left, ctrl);
        assert_eq!(f.at, 6);
        f.key(Key::Delete, ctrl);
        assert_eq!(f.text, "hello  ");
        f.set("a👩‍💻");
        f.key(Key::Backspace, Mods::default());
        assert_eq!(f.text, "a");
        f.select_all();
        f.insert("x\ny");
        assert_eq!(f.text, "x y");
        f.select_all();
        f.insert_lines("x\r\n\ty");
        assert_eq!(f.text, "x\n y");
    }

    #[test]
    fn undoes_and_finds_places() {
        let mut f = Field::default();
        f.set("ab");
        for c in ["c", "d"] {
            f.insert(c);
        }
        f.key(Key::Backspace, Mods::default());
        f.key(Key::Backspace, Mods::default());
        assert_eq!(f.text, "ab");
        f.undo(false);
        assert_eq!((f.text.as_str(), f.at), ("abcd", 4));
        f.undo(false);
        assert_eq!(f.text, "ab");
        f.undo(true);
        assert_eq!(f.text, "abcd");
        // Ten wide for each character.
        let wide = |t: &str| t.chars().count() as f32 * 10.0;
        assert_eq!([-5.0, 4.0, 6.0, 26.0, 900.0].map(|x| f.nearest(x, wide)), [0, 0, 1, 3, 4]);
    }
}
