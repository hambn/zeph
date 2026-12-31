//! What was copied, kept on this machine in files only its owner can read.

use crate::{dirs, md5, room, time};
use crate::colors::Shade;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Text,
    Link,
    Color,
    Files,
    Image,
}

#[derive(Clone, Debug)]
pub struct Clip {
    pub id: u64,
    pub time: u64,
    pub pinned: bool,
    pub kind: Kind,
    /// The text, or as much of it as is needed to find it by. For a picture, its mark.
    pub text: String,
    /// Recognized OCR text for copied pictures or files (kept in `<id>.ocr`).
    pub ocr: String,
    /// Bytes in all, when there is more in a file.
    pub size: usize,
}

#[derive(Default)]
pub struct Clips {
    /// Newest first.
    pub list: Vec<Clip>,
    /// How many to keep, besides those that are pinned.
    pub keep: usize,
    next: u64,
    dirty: bool,
}

const HEAD: usize = 1024;
const MOST_TEXT: usize = 2 << 20;

fn dir() -> PathBuf {
    dirs::state().join("clips")
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t").replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut c = s.chars();
    while let Some(x) = c.next() {
        o.push(match x {
            '\\' => match c.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(c) => c,
                None => break,
            },
            x => x,
        });
    }
    o
}

/// What sort of thing a text is.
pub fn sort(text: &str) -> Kind {
    let t = text.trim();
    let link = |t: &str| (t.starts_with("https://") || t.starts_with("http://")) && t.len() > 10 && !t.contains(char::is_whitespace);
    if link(t) {
        Kind::Link
    } else if t.len() < 60 && (t.starts_with('#') || t.contains('(')) && Shade::read(t).is_some() {
        Kind::Color
    } else {
        Kind::Text
    }
}

impl Clips {
    pub fn load() -> Clips {
        let mut c = Clips { next: 1, keep: 500, ..Clips::default() };
        for l in std::fs::read_to_string(dir().join("list")).unwrap_or_default().lines() {
            let p: Vec<&str> = l.splitn(6, '\t').collect();
            let [id, time, pin, kind, size, text] = p[..] else { continue };
            let kind = match kind {
                "link" => Kind::Link,
                "color" => Kind::Color,
                "files" => Kind::Files,
                "image" => Kind::Image,
                _ => Kind::Text,
            };
            if let (Ok(id), Ok(time), Ok(size)) = (id.parse(), time.parse(), size.parse()) {
                c.next = c.next.max(id + 1);
                let ocr = if matches!(kind, Kind::Image | Kind::Files) {
                    std::fs::read_to_string(dir().join(format!("{id}.ocr"))).unwrap_or_default()
                } else {
                    String::new()
                };
                c.list.push(Clip { id, time, pinned: pin == "1", kind, text: unescape(text), ocr, size });
            }
        }
        c
    }

    pub fn save(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let mut s = String::new();
        for c in &self.list {
            let k = match c.kind {
                Kind::Text => "text",
                Kind::Link => "link",
                Kind::Color => "color",
                Kind::Files => "files",
                Kind::Image => "image",
            };
            s += &format!("{}\t{}\t{}\t{k}\t{}\t{}\n", c.id, c.time, c.pinned as u8, c.size, escape(&c.text));
        }
        make_dir();
        let _ = dirs::write(&dir().join("list"), s.as_bytes());
    }

    fn put(&mut self, kind: Kind, text: String, size: usize, body: Option<&[u8]>) -> u64 {
        self.dirty = true;
        // The same thing again only moves to the top.
        if let Some(i) = self.list.iter().position(|c| c.kind == kind && c.size == size && c.text == text && (body.is_none() || kind == Kind::Image || std::fs::read(self.path(c)).ok().as_deref() == body)) {
            let mut c = self.list.remove(i);
            c.time = time::now();
            let id = c.id;
            self.list.insert(0, c);
            return id;
        }
        let c = Clip { id: self.next, time: time::now(), pinned: false, kind, text, ocr: String::new(), size };
        self.next += 1;
        if let Some(b) = body {
            make_dir();
            if dirs::write(&self.path(&c), b).is_err() {
                return 0;
            }
        }
        let id = c.id;
        self.list.insert(0, c);
        while self.list.iter().filter(|c| !c.pinned).count() > self.keep {
            if let Some(i) = self.list.iter().rposition(|c| !c.pinned) {
                let id = self.list[i].id;
                self.remove(id);
            }
        }
        self.fit();
        id
    }

    /// Forget the oldest with a file until there is room for all.
    fn fit(&mut self) {
        let held = |c: &Clip| if c.kind == Kind::Image || c.size > c.text.len() { c.size as u64 } else { 0 };
        while self.list.iter().map(held).sum::<u64>() > room::CLIPS {
            let Some(i) = self.list.iter().skip(1).rposition(|c| !c.pinned && held(c) > 0) else { return };
            let id = self.list[i + 1].id;
            self.remove(id);
        }
    }

    pub fn text(&mut self, t: &str) -> u64 {
        if t.trim().is_empty() || t.len() > MOST_TEXT {
            return 0;
        }
        if t.len() <= HEAD {
            return self.put(sort(t), t.into(), t.len(), None);
        }
        let mut end = HEAD;
        while !t.is_char_boundary(end) {
            end -= 1;
        }
        self.put(Kind::Text, t[..end].into(), t.len(), Some(t.as_bytes()))
    }

    pub fn files(&mut self, f: &[String]) -> u64 {
        let t = f.join("\n");
        if t.is_empty() || t.len() > HEAD * 16 { 0 } else { self.put(Kind::Files, t.clone(), t.len(), None) }
    }

    pub fn image(&mut self, bytes: &[u8]) -> u64 {
        if bytes.is_empty() || bytes.len() > room::CLIP { 0 } else { self.put(Kind::Image, md5::hex(bytes), bytes.len(), Some(bytes)) }
    }

    pub fn get(&self, id: u64) -> Option<&Clip> {
        self.list.iter().find(|c| c.id == id)
    }

    /// Where a clip's picture or long text is.
    pub fn path(&self, c: &Clip) -> PathBuf {
        dir().join(format!("{}.{}", c.id, if c.kind == Kind::Image { "png" } else { "txt" }))
    }

    /// Store recognized OCR text for a picture or file clip.
    pub fn set_ocr(&mut self, id: u64, text: String) {
        let trimmed: String = text.trim().chars().take(32_000).collect();
        if let Some(c) = self.list.iter_mut().find(|c| c.id == id) {
            c.ocr = trimmed.clone();
            let path = dir().join(format!("{id}.ocr"));
            if trimmed.is_empty() {
                let _ = std::fs::remove_file(path);
            } else {
                make_dir();
                let _ = dirs::write(&path, trimmed.as_bytes());
            }
        }
    }

    /// All of a clip's text.
    pub fn full(&self, c: &Clip) -> String {
        if c.kind != Kind::Image && c.size > c.text.len() { std::fs::read_to_string(self.path(c)).unwrap_or_else(|_| c.text.clone()) } else { c.text.clone() }
    }

    pub fn pin(&mut self, id: u64) -> bool {
        self.dirty = true;
        self.list.iter_mut().find(|c| c.id == id).is_some_and(|c| {
            c.pinned = !c.pinned;
            c.pinned
        })
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(i) = self.list.iter().position(|c| c.id == id) {
            let c = self.list.remove(i);
            if c.kind == Kind::Image || c.size > c.text.len() {
                let _ = std::fs::remove_file(self.path(&c));
            }
            let _ = std::fs::remove_file(dir().join(format!("{id}.ocr")));
            self.dirty = true;
        }
    }

    /// Forget all but what was pinned.
    pub fn clear(&mut self) {
        for id in self.list.iter().filter(|c| !c.pinned).map(|c| c.id).collect::<Vec<_>>() {
            self.remove(id);
        }
        self.save();
    }
}

fn make_dir() {
    let _ = crate::dirs::private(&dir());
}
