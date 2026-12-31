//! One file of settings: JSON, with the notes that someone wrote in it. It is
//! changed in place, so that all else in it stays as it was written.

use crate::json::Json;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Doc {
    pub path: PathBuf,
    pub text: String,
    /// Whether it is another than on the drive.
    pub changed: bool,
    /// The line where it cannot be read.
    pub wrong: Option<usize>,
    pub all: Vec<Member>,
    maps: Vec<Map>,
}

/// A name with what stands behind it.
#[derive(Clone, Debug)]
pub struct Member {
    /// With the names of all it is in before it.
    pub key: String,
    pub what: What,
    /// Where the name begins, and where the value is.
    from: usize,
    at: Range<usize>,
    comma: Option<usize>,
    /// The one of `maps` it is in.
    of: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// More names, in one of `maps`.
    Map(usize),
    Text(String),
    List(String),
    /// `null`, which is the same as not being there.
    Nothing,
}

#[derive(Clone, Debug)]
struct Map {
    /// The keys of what is in it begin with that.
    start: String,
    open: usize,
    close: usize,
}

/// What was written about a member: the lines above it, and what follows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notes {
    pub above: Vec<String>,
    pub beside: Option<String>,
}

/// Text as JSON writes it.
pub fn quoted(t: &str) -> String {
    let mut s = String::from("\"");
    for c in t.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\t' => s.push_str("\\t"),
            c if c < ' ' => s.push_str(&format!("\\u{:04x}", c as u32)),
            c => s.push(c),
        }
    }
    s + "\""
}

/// A value as JSON writes it: `true`, `10`, `"Glass"` or `["Lock", "Help"]`.
pub fn written(value: &str, list: bool) -> String {
    match value {
        v if list => format!("[{}]", v.split(',').map(str::trim).filter(|w| !w.is_empty()).map(quoted).collect::<Vec<_>>().join(", ")),
        "yes" => "true".into(),
        "no" => "false".into(),
        v if v.parse::<i64>().is_ok_and(|n| n.to_string() == v) => v.into(),
        v => quoted(v),
    }
}

impl Doc {
    pub fn new(path: &Path, text: String) -> Doc {
        let mut d = Doc { path: path.into(), text, changed: false, wrong: None, all: Vec::new(), maps: Vec::new() };
        d.read();
        d
    }

    /// Whether notes may be written in it.
    pub fn noted(&self) -> bool {
        self.path.extension().is_none_or(|e| e != "json")
    }

    fn read(&mut self) {
        let mut r = Reader { t: &self.text, i: 0, all: Vec::new(), maps: Vec::new() };
        let done = r.file();
        let i = r.i.min(self.text.len());
        let wrong = done.is_none().then(|| self.text.as_bytes()[..i].iter().filter(|c| **c == b'\n').count() + 1);
        (self.all, self.maps, self.wrong) = (r.all, r.maps, wrong);
    }

    fn put(&mut self, at: Range<usize>, t: &str) {
        self.text.replace_range(at, t);
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.all.iter().rev().filter(|m| m.key == key).find_map(Member::text)
    }

    /// Whether anything in it has a key that begins so.
    pub fn any(&self, start: &str) -> bool {
        self.all.iter().any(|m| m.key.starts_with(start) && m.text().is_some())
    }

    /// Keep a value: in the place of the old one, or behind what is alike.
    pub fn set(&mut self, key: &str, value: &str, list: bool) {
        if self.wrong.is_some() {
            return;
        }
        self.changed = true;
        if let Some(m) = self.all.iter().rfind(|m| m.key == key && !matches!(m.what, What::Map(_))) {
            let new = written(value, list || matches!(m.what, What::List(_)));
            self.put(m.at.clone(), &new);
        } else {
            self.add(key, &written(value, list));
        }
        self.read();
    }

    fn nl(&self) -> &'static str {
        if self.text.contains("\r\n") { "\r\n" } else { "\n" }
    }

    /// The blanks that begin the line of `at`.
    fn indent(&self, at: usize) -> &str {
        let line = &self.text[self.line(at)..];
        &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
    }

    /// Where the line of `at` begins.
    fn line(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    fn members(&self, map: usize) -> impl DoubleEndedIterator<Item = &Member> {
        self.all.iter().filter(move |m| m.of == map)
    }

    fn add(&mut self, key: &str, raw: &str) {
        if self.maps.is_empty() {
            let nl = if self.text.is_empty() || self.text.ends_with('\n') { "" } else { "\n" };
            self.text += &format!("{nl}{{\n}}\n");
            self.read();
        }
        let (mut map, mut rest) = (0, key);
        while let Some((m, left)) = self.members(map).find_map(|m| match m.what {
            What::Map(i) => Some((i, m.key[self.maps[map].start.len()..].len())).filter(|(_, n)| rest.as_bytes().get(*n) == Some(&b'.') && m.key.ends_with(&rest[..*n])),
            _ => None,
        }) {
            (map, rest) = (m, &rest[left + 1..]);
        }
        let Map { start, open, close } = self.maps[map].clone();
        let base = self.indent(open).to_string();
        let unit = if self.text.contains("\n\t") { "\t" } else { "  " };
        let nl = self.nl();
        let last = self.members(map).next_back().cloned();
        let first = self.members(map).next().cloned();
        let inline = first.is_some() && !self.text[open..close].contains('\n');
        let deep = match &first {
            Some(m) if self.text[self.line(m.from)..m.from].trim().is_empty() => self.indent(m.from).to_string(),
            _ => format!("{base}{unit}"),
        };
        // A name with a value already cannot hold more names.
        let taken = |s: &str| self.all.iter().any(|m| m.key == format!("{start}{s}"));
        let names: Vec<&str> = match rest.split_once('.') {
            Some((s, _)) if !taken(s) => rest.split('.').collect(),
            _ => vec![rest],
        };
        let mut new = String::new();
        for (i, n) in names.iter().enumerate() {
            new += &quoted(n);
            new += ": ";
            if i + 1 < names.len() {
                new += &if inline { "{ ".to_string() } else { format!("{{{nl}{deep}{}", unit.repeat(i + 1)) };
            }
        }
        new += raw;
        for i in (1..names.len()).rev() {
            new += &if inline { " }".to_string() } else { format!("{nl}{deep}{}}}", unit.repeat(i - 1)) };
        }
        if inline {
            let end = last.as_ref().map_or(open + 1, |m| m.comma.map_or(m.at.end, |c| c + 1));
            let comma = if last.is_some_and(|m| m.comma.is_none()) { "," } else { "" };
            return self.put(end..end, &format!("{comma} {new}"));
        }
        let end = open + self.text[open..close].trim_end().len();
        let tail = if self.text[end..close].contains('\n') { String::new() } else { format!("{nl}{base}") };
        self.put(end..if tail.is_empty() { end } else { close }, &format!("{nl}{deep}{new}{tail}"));
        if let Some(m) = last.filter(|m| m.comma.is_none()) {
            self.put(m.at.end..m.at.end, ",");
        }
    }

    /// Take a value out, and what it was in if nothing is left there.
    pub fn drop(&mut self, key: &str) {
        while let Some(i) = self.all.iter().position(|m| m.key == key && !matches!(m.what, What::Map(_))).filter(|_| self.wrong.is_none()) {
            self.changed = true;
            let mut of = self.all[i].of;
            self.cut(i);
            self.read();
            while of > 0 && self.members(of).next().is_none() {
                let (Some(i), m) = (self.all.iter().position(|m| m.what == What::Map(of)), &self.maps[of]) else { break };
                if !self.text[m.open + 1..m.close].trim().is_empty() {
                    break;
                }
                of = self.all[i].of;
                self.cut(i);
                self.read();
            }
        }
    }

    fn cut(&mut self, i: usize) {
        let m = self.all[i].clone();
        let start = self.line(m.from);
        let mut end = m.comma.map_or(m.at.end, |c| c + 1);
        let before = self.members(m.of).take_while(|o| o.from < m.from).last().filter(|_| m.comma.is_none()).and_then(|o| o.comma);
        let rest = &self.text[end..];
        let line = rest.find('\n').map_or(rest.len(), |n| n + 1);
        let after = rest[..line].trim();
        let own = self.text[start..m.from].trim().is_empty() && (after.is_empty() || after.starts_with("//"));
        if own {
            end += line;
            self.put(start..end, "");
        } else {
            let blanks = rest.len() - rest.trim_start_matches(' ').len();
            self.put(m.from..end + if m.comma.is_some() { blanks } else { 0 }, "");
        }
        if let Some(c) = before {
            // Up to where it stood, if nothing is between them.
            let upto = if !own && self.text[c + 1..m.from].trim().is_empty() { m.from } else { c + 1 };
            self.put(c..upto, "");
        }
    }

    /// What is written about a member of this key.
    pub fn notes(&self, key: &str) -> Notes {
        let Some(m) = self.all.iter().rfind(|m| m.key == key) else { return Notes::default() };
        let end = |o: &Member| {
            let e = o.comma.map_or(o.at.end, |c| c + 1);
            self.text[e..].find('\n').map_or(self.text.len(), |n| e + n)
        };
        let from = self.members(m.of).take_while(|o| o.from < m.from).last().map_or(self.maps[m.of].open + 1, end).min(m.from);
        let behind = m.comma.map_or(m.at.end, |c| c + 1);
        let next = self.members(m.of).find(|o| o.from > m.from).map_or(self.maps[m.of].close, |o| o.from);
        let mut beside = notes(&self.text[m.at.end..behind]);
        beside.extend(notes(&self.text[behind..end(m).min(next).max(behind)]));
        Notes { above: notes(&self.text[from..m.from]), beside: (!beside.is_empty()).then(|| beside.join(" ")) }
    }

    /// What is written before all, after all, and at the ends of what is in it.
    pub fn loose(&self) -> Vec<String> {
        let Some(root) = self.maps.first() else { return notes(&self.text) };
        let mut v = notes(&self.text[..root.open]);
        for (i, m) in self.maps.iter().enumerate() {
            let from = self.members(i).next_back().map_or(m.open + 1, |o| {
                let e = o.comma.map_or(o.at.end, |c| c + 1);
                self.text[e..].find('\n').map_or(e, |n| e + n)
            });
            v.extend(notes(&self.text[from.min(m.close)..m.close]));
        }
        v.extend(notes(&self.text[root.close + 1..]));
        v
    }

    /// Write notes to a member that has none.
    pub fn note(&mut self, key: &str, n: &Notes) {
        let Some(m) = self.all.iter().rfind(|m| m.key == key).filter(|_| self.noted()) else { return };
        let (from, end) = (m.from, m.comma.map_or(m.at.end, |c| c + 1));
        let alone = self.text[self.line(from)..from].trim().is_empty();
        if let Some(b) = n.beside.as_ref().filter(|b| alone || b.starts_with("/*")) {
            self.put(end..end, &format!(" {b}"));
        }
        if alone && !n.above.is_empty() {
            let lines = format!("{}{}", self.nl(), self.indent(from));
            self.put(from..from, &n.above.iter().map(|l| format!("{l}{lines}")).collect::<String>());
        }
        self.changed = true;
        self.read();
    }

    /// Write what a key is for above it, if nobody wrote anything there.
    pub fn say(&mut self, key: &str) {
        if let Some(l) = super::says(key).filter(|_| self.notes(key) == Notes::default()) {
            self.note(key, &Notes { above: vec![l], beside: None });
        }
    }

    /// Take out the line right above a member, if it is this one.
    pub fn unnote(&mut self, key: &str, line: &str) {
        let Some(m) = self.all.iter().rfind(|m| m.key == key) else { return };
        let end = self.line(m.from);
        let from = self.line(end.saturating_sub(1));
        if from < end && self.text[from..end].trim() == line {
            self.put(from..end, "");
            self.changed = true;
            self.read();
        }
    }

    /// Whether nothing is left in it, notes neither.
    pub fn is_empty(&self) -> bool {
        self.wrong.is_none() && self.all.is_empty() && self.loose().is_empty()
    }
}

impl Member {
    pub fn text(&self) -> Option<&str> {
        match &self.what {
            What::Text(t) | What::List(t) => Some(t),
            _ => None,
        }
    }
}

/// The notes in a part of the text that has nothing else but signs.
fn notes(t: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut rest = t;
    while let Some(i) = rest.find("//").into_iter().chain(rest.find("/*")).min() {
        let from = &rest[i..];
        let end = if from.starts_with("//") { from.find('\n').unwrap_or(from.len()) } else { from[2..].find("*/").map_or(from.len(), |e| e + 4) };
        v.push(from[..end].trim_end().to_string());
        rest = &from[end..];
    }
    v
}

struct Reader<'t> {
    t: &'t str,
    i: usize,
    all: Vec<Member>,
    maps: Vec<Map>,
}

impl Reader<'_> {
    fn at(&self) -> Option<u8> {
        self.t.as_bytes().get(self.i).copied()
    }

    /// Past blanks and notes.
    fn space(&mut self) -> Option<()> {
        loop {
            let rest = &self.t[self.i..];
            let blank = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '\u{feff}').len();
            self.i += blank;
            let rest = &rest[blank..];
            self.i += if rest.starts_with("//") {
                rest.find('\n').unwrap_or(rest.len())
            } else if rest.starts_with("/*") {
                rest[2..].find("*/")? + 4
            } else {
                return Some(());
            };
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        let is = self.at() == Some(c);
        self.i += is as usize;
        is
    }

    fn string(&mut self) -> Option<String> {
        let from = self.i;
        let b = self.t.as_bytes();
        let mut i = from + 1;
        loop {
            match b.get(i)? {
                b'"' => break,
                b'\n' => return None,
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
        let Json::Str(s) = Json::read(self.t.get(from..i + 1)?)? else { return None };
        self.i = i + 1;
        Some(s)
    }

    fn file(&mut self) -> Option<()> {
        self.space()?;
        if self.i == self.t.len() {
            return Some(());
        }
        self.map(String::new(), 0)?;
        self.space()?;
        (self.i == self.t.len()).then_some(())
    }

    fn map(&mut self, start: String, deep: usize) -> Option<usize> {
        let open = self.i;
        if deep > 20 || !self.eat(b'{') {
            return None;
        }
        let of = self.maps.len();
        self.maps.push(Map { start: start.clone(), open, close: open });
        loop {
            self.space()?;
            if self.eat(b'}') {
                self.maps[of].close = self.i - 1;
                return Some(of);
            }
            let from = self.i;
            if self.at()? != b'"' {
                return None;
            }
            let key = start.clone() + &self.string()?;
            self.space()?;
            if !self.eat(b':') {
                return None;
            }
            self.space()?;
            let i = self.all.len();
            self.all.push(Member { key: key.clone(), what: What::Nothing, from, at: self.i..self.i, comma: None, of });
            let what = if self.at()? == b'{' { What::Map(self.map(key + ".", deep + 1)?) } else { self.value(deep)? };
            self.all[i].what = what;
            self.all[i].at.end = self.i;
            let end = self.i;
            self.space()?;
            let comma = self.i;
            if self.eat(b',') {
                self.all[i].comma = Some(comma);
            } else if self.at()? != b'}' {
                // The line that lacks something, not the next one.
                self.i = end;
                return None;
            }
        }
    }

    fn value(&mut self, deep: usize) -> Option<What> {
        Some(match self.at()? {
            b'"' => What::Text(self.string()?),
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                loop {
                    self.space()?;
                    if self.eat(b']') {
                        return Some(What::List(v.join(", ")));
                    }
                    if deep > 20 {
                        return None;
                    }
                    if self.at()? == b'{' {
                        // Not ours, but it stays.
                        let (all, maps) = (self.all.len(), self.maps.len());
                        self.map(String::new(), deep + 1)?;
                        self.all.truncate(all);
                        self.maps.truncate(maps);
                    } else if let What::Text(t) | What::List(t) = self.value(deep + 1)? {
                        v.push(t);
                    }
                    self.space()?;
                    if !self.eat(b',') && self.at()? != b']' {
                        return None;
                    }
                }
            }
            _ => {
                let from = self.i;
                while self.at().is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)) {
                    self.i += 1;
                }
                match &self.t[from..self.i] {
                    "true" => What::Text("yes".into()),
                    "false" => What::Text("no".into()),
                    "null" => What::Nothing,
                    n if n.parse::<f64>().is_ok() => What::Text(n.into()),
                    _ => {
                        self.i = from;
                        return None;
                    }
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(t: &str) -> Doc {
        let d = Doc::new(Path::new("settings.jsonc"), t.into());
        assert_eq!(d.wrong, None, "{t}");
        d
    }

    #[test]
    fn changes_only_what_it_should() {
        let mut d = doc("// mine\n{\n  \"look\": {\n    \"theme\": \"Clear\", // calm\n    \"accent\": \"Blue\" // sea\n  },\n  \"web.on\": false,\n  \"odd\": [{\"a\": 1}, 2],\n}\n");
        assert_eq!(d.get("look.accent"), Some("Blue"));
        assert_eq!(d.get("web.on"), Some("no"));
        d.set("look.theme", "Glass", false);
        d.set("look.blur", "On", false);
        d.set("home.buttons", "Lock, Help", true);
        d.set("home.count", "8", false);
        d.set("ext.a.b.on", "yes", false);
        assert_eq!(
            d.text,
            "// mine\n{\n  \"look\": {\n    \"theme\": \"Glass\", // calm\n    \"accent\": \"Blue\", // sea\n    \"blur\": \"On\"\n  },\n  \"web.on\": false,\n  \"odd\": [{\"a\": 1}, 2],\n  \"home\": {\n    \"buttons\": [\"Lock\", \"Help\"],\n    \"count\": 8\n  },\n  \"ext\": {\n    \"a\": {\n      \"b\": {\n        \"on\": true\n      }\n    }\n  }\n}\n"
        );
        assert_eq!(d.get("home.buttons"), Some("Lock, Help"));
        assert_eq!(d.notes("look.accent").beside.as_deref(), Some("// sea"));
        for k in ["ext.a.b.on", "home.count", "home.buttons", "look.blur", "look.accent", "web.on"] {
            d.drop(k);
            assert_eq!((d.get(k), d.wrong), (None, None), "{k}: {}", d.text);
        }
        assert_eq!(d.text, "// mine\n{\n  \"look\": {\n    \"theme\": \"Glass\" // calm\n  },\n  \"odd\": [{\"a\": 1}, 2]\n}\n");
    }

    #[test]
    fn keeps_to_one_line() {
        let mut d = doc("{ \"look\": { \"theme\": \"Clear\" } }");
        d.set("look.blur", "Off", false);
        d.set("web.on", "no", false);
        assert_eq!(d.text, "{ \"look\": { \"theme\": \"Clear\", \"blur\": \"Off\" }, \"web\": { \"on\": false } }");
        d.drop("look.theme");
        d.drop("web.on");
        assert_eq!(d.text, "{ \"look\": { \"blur\": \"Off\" } }");
        let mut d = doc("");
        d.set("a.b", "c \"d\" \\", false);
        assert_eq!(d.text, "{\n  \"a\": {\n    \"b\": \"c \\\"d\\\" \\\\\"\n  }\n}\n");
        d.set("a.b.c", "1.50", false);
        assert_eq!((d.get("a.b"), d.get("a.b.c")), (Some("c \"d\" \\"), Some("1.50")));
        d.drop("a.b");
        d.drop("a.b.c");
        assert_eq!(d.text, "{\n}\n");
    }

    #[test]
    fn says_where_it_is_wrong() {
        for (t, line) in [("{\n\"a\": 1\n\"b\": 2\n}", 2), ("{\n\"a\": yes\n}", 2), ("{\n\"a\": 1,", 2), ("[1]", 1), ("{} {}", 1), ("{\n\"a\": \"b\n}", 2), ("{ /* x", 1)] {
            let mut d = Doc::new(Path::new("x.json"), t.into());
            assert_eq!(d.wrong, Some(line), "{t}");
            d.set("a", "2", false);
            assert_eq!(d.text, t);
        }
    }

    #[test]
    fn harm_comes_to_no_text() {
        // Whatever is cut off or added, what it does not know stays.
        let t = "/*é*/{\"a\":{\"x\":1,/*n*/\"y\":[\"ü\",{\"q\":[]}]},\n// ö\n\"b\":\"\\u00e9\",}";
        for i in (0..t.len()).filter(|i| t.is_char_boundary(*i)) {
            for j in (i..t.len()).filter(|j| t.is_char_boundary(*j)) {
                let mut d = Doc::new(Path::new("x.jsonc"), format!("{}{}", &t[..i], &t[j..]));
                if d.wrong.is_none() {
                    for (k, v) in [("a.z", "1"), ("c.d.e", "yes"), ("b", "2"), ("a.x", "3")] {
                        d.set(k, v, false);
                        assert_eq!((d.wrong, d.get(k)), (None, Some(v)), "{k} in {}", d.text);
                    }
                    for k in ["a.z", "a.x", "b", "c.d.e"] {
                        d.drop(k);
                        assert_eq!((d.wrong, d.get(k)), (None, None), "{k} in {}", d.text);
                    }
                }
            }
        }
    }
}
