//! What the user chose, in JSON that can also be edited by hand: one file, or
//! as many as they like.

mod doc;
mod place;

pub use doc::{quoted, written};
pub use place::{arranges, folder, move_to, settled, source, stamp, usual};

use doc::{Doc, Notes};
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Every `.json` and `.jsonc` file in the folder, by name: what a later one
/// says counts. What is not known here is kept as it stands, notes included,
/// so that an older program never loses a newer one's choices.
#[derive(Default, Clone, Debug)]
pub struct Settings {
    docs: Vec<Doc>,
    /// Files that nothing is left in.
    gone: Vec<PathBuf>,
}

/// What only the settings themselves know of their keys.
pub struct Keys {
    /// Whether a value is a list, with commas in between.
    pub list: fn(&str) -> bool,
    /// Whether names that begin so are ours, to leave alone the files that
    /// aren't. `look` is, `dependencies` is not.
    pub ours: fn(&str) -> bool,
}

pub static KEYS: OnceLock<Keys> = OnceLock::new();

/// Whether there is a file for each part. Told by itself once there are some.
pub const FILES: &str = "config.files";
pub const MANY: &str = "One for each part";
/// Whether they may have notes.
pub const KIND: &str = "config.kind";
pub const PLAIN: &str = "JSON";

const MAIN: &str = "zeph";
/// What belongs to no part, and stays in the main file.
const LOOSE: &[&str] = &["config", "update", "launcher"];
const HEAD: &str = "// The settings of Zeph. Change them here or in Zeph itself, it is the same.\n// All there is to set, with what each can be: zeph config\n";

/// How keys began in the versions that wrote lines, and how they begin now.
const RENAMED: &[(&str, &str)] = &[("look.motion", "window.motion"), ("media.", "playing.")];

fn stem(p: &Path) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

fn group(key: &str) -> &str {
    key.split('.').next().unwrap_or(key)
}

fn is_list(key: &str) -> bool {
    KEYS.get().is_some_and(|k| (k.list)(key))
}

impl Settings {
    /// What versions before wrote: `key = value` lines, and notes behind `#`.
    pub fn read(t: &str) -> Settings {
        let mut s = Settings::default();
        let mut above = Vec::new();
        for l in t.lines().map(str::trim) {
            let Some((k, v)) = l.split_once('=').filter(|_| !l.starts_with('#')) else {
                if !l.is_empty() {
                    above.push(format!("// {}", l.trim_start_matches('#').trim()));
                }
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let key = RENAMED.iter().find_map(|(from, to)| Some(format!("{to}{}", k.strip_prefix(from)?))).unwrap_or(k.into());
            s.set(&key, Some(v));
            if let Some(d) = s.docs.iter_mut().rfind(|d| d.get(&key).is_some()) {
                d.note(&key, &Notes { above: std::mem::take(&mut above), beside: None });
            }
        }
        s
    }

    /// One file, whose text this is.
    pub fn of(t: &str) -> Settings {
        Settings { docs: vec![Doc::new(Path::new("zeph.jsonc"), t.into())], gone: Vec::new() }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.docs.iter().rev().find_map(|d| d.get(key))
    }

    /// Whether anything was set whose key begins so.
    pub fn any(&self, start: &str) -> bool {
        self.docs.iter().any(|d| d.any(start))
    }

    /// Everything that was set, with the start of the key left out.
    pub fn below<'a>(&'a self, start: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.docs.iter().flat_map(move |d| d.all.iter().filter_map(move |m| Some((m.key.strip_prefix(start)?, m.text()?))))
    }

    /// `None` goes back to what the program would do by itself.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        let Some(v) = value else {
            return self.docs.iter_mut().for_each(|d| d.drop(key));
        };
        if self.get(key) == Some(v) {
            return;
        }
        let i = match self.docs.iter().rposition(|d| d.get(key).is_some()) {
            Some(i) => i,
            None => self.place(key),
        };
        self.docs[i].set(key, v, is_list(key));
    }

    /// Whether someone wrote a note about a key, who would miss the line.
    pub fn is_noted(&self, key: &str) -> bool {
        self.docs.iter().any(|d| d.get(key).is_some() && d.is_noted(key))
    }

    /// The file for something new: where the like of it is, or the main one.
    fn place(&mut self, key: &str) -> usize {
        let g = group(key);
        if let Some(i) = self.docs.iter().rposition(|d| d.all.iter().any(|m| group(&m.key) == g)) {
            return i;
        }
        let name = if self.get(FILES) == Some(MANY) && !LOOSE.contains(&g) { g } else { MAIN };
        if let Some(i) = self.docs.iter().position(|d| stem(&d.path) == name) {
            return i;
        }
        // One file of any name is the main one.
        if let (MAIN, [_]) = (name, &self.docs[..]) {
            return 0;
        }
        self.begin(name, self.is_plain())
    }

    /// Whether a new file has no notes. It is as all the others are.
    fn is_plain(&self) -> bool {
        match self.get(KIND) {
            Some(k) => k == PLAIN,
            None => !self.docs.is_empty() && self.docs.iter().all(|d| !d.noted()),
        }
    }

    fn begin(&mut self, name: &str, plain: bool) -> usize {
        let mut text = String::from("{\n}\n");
        if name == MAIN && !plain {
            text.insert_str(0, HEAD);
        }
        let path = PathBuf::from(format!("{name}.{}", if plain { "json" } else { "jsonc" }));
        self.docs.push(Doc::new(&path, text));
        self.docs.len() - 1
    }

    /// Put everything where [`FILES`] and [`KIND`] want it.
    pub fn arrange(&mut self) {
        if self.wrong().is_some() {
            return;
        }
        let mut new = Settings::default();
        let main = new.begin(MAIN, self.is_plain());
        for k in [KIND, FILES] {
            if let Some(v) = self.get(k) {
                new.set(k, Some(v));
            }
        }
        let mut told: Vec<String> = Vec::new();
        for (d, m) in self.docs.iter().flat_map(|d| d.all.iter().map(move |m| (d, m))) {
            if let doc::What::Map(_) = m.what {
                continue;
            }
            // The last one of a key counts.
            let i = new.place(&m.key);
            if new.docs[i].all.iter().any(|o| o.key == m.key) {
                new.docs[i].drop(&m.key);
            }
            new.docs[i].bring(&m.key, d.raw(m));
            new.docs[i].note(&m.key, &d.notes(&m.key));
            for (at, _) in m.key.match_indices('.') {
                let up = &m.key[..at];
                if !told.iter().any(|t| t == up) {
                    told.push(up.into());
                    new.docs[i].note(up, &d.notes(up));
                }
            }
        }
        let loose: Vec<String> = self.docs.iter().flat_map(|d| d.loose()).filter(|l| !HEAD.contains(l.as_str())).collect();
        if new.docs[main].noted() && !loose.is_empty() {
            let at = new.docs[main].text.find('{').unwrap_or(0);
            let text = &new.docs[main].text;
            new.docs[main] = Doc::new(&new.docs[main].path, format!("{}{}\n{}", &text[..at], loose.join("\n"), &text[at..]));
        }
        // Nothing may get lost on the way.
        let same = |a: &Settings, b: &Settings| a.below("").all(|(k, _)| a.get(k) == b.get(k));
        if !same(self, &new) || !same(&new, self) || new.wrong().is_some() {
            return;
        }
        let dir = self.docs.iter().find_map(|d| d.path.parent()).unwrap_or(Path::new("")).to_path_buf();
        for d in &mut new.docs {
            d.path = dir.join(&d.path);
            d.changed = true;
        }
        new.gone = self.docs.iter().map(|d| d.path.clone()).filter(|p| !new.docs.iter().any(|d| d.path == *p)).collect();
        *self = new;
    }

    /// Take what another has and this one does not.
    pub fn fill(&mut self, from: &Settings) {
        for (k, v) in from.below("") {
            if self.get(k).is_none() {
                self.set(k, Some(v));
            }
        }
    }

    /// The file that cannot be read, and the line where that begins.
    pub fn wrong(&self) -> Option<String> {
        self.docs.iter().find_map(|d| Some(format!("{}, line {}", d.path.file_name()?.to_string_lossy(), d.wrong?)))
    }

    /// The files, by their names.
    pub fn files(&self) -> Vec<String> {
        self.docs.iter().filter_map(|d| Some(d.path.file_name()?.to_string_lossy().into_owned())).collect()
    }

    pub fn save(&mut self) -> Result<()> {
        if let Some(w) = self.wrong() {
            return Err(Error::other(format!("there is a mistake in {w}")));
        }
        place::write(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &Settings) -> String {
        s.docs.iter().map(|d| d.text.replace(HEAD, "")).collect()
    }

    #[test]
    fn takes_over_the_lines_of_before() {
        let mut s = Settings::read("# mine\nlook.theme = Clear\nodd line\nnew.thing=1\nlook.theme = Midnight\nmedia.on = no\nlook.motion = None\n");
        assert_eq!(s.get("look.theme"), Some("Midnight"));
        assert_eq!((s.get("playing.on"), s.get("window.motion")), (Some("no"), Some("None")));
        s.set("look.theme", Some("Glass"));
        s.set("window.motion", None);
        s.set("nothing", None);
        assert_eq!(text(&s), "{\n  \"look\": {\n    // mine\n    \"theme\": \"Glass\"\n  },\n  \"new\": {\n    // odd line\n    \"thing\": 1\n  },\n  \"playing\": {\n    \"on\": false\n  }\n}\n");
        s.fill(&Settings::read("look.theme = Clear\nweb.on = no\n"));
        assert_eq!((s.get("look.theme"), s.get("web.on")), (Some("Glass"), Some("no")));
        assert!(s.any("web.") && !s.any("files."));
    }

    #[test]
    fn goes_into_many_files_and_back() {
        let t = "// top\n{\n  // how it looks\n  \"look\": {\n    // calm\n    \"theme\": \"Clear\", // or Glass\n    \"accent\": null\n  },\n  \"odd\": [{\"a\": 1}],\n  \"web\": { \"on\": false },\n  // the end\n}\n";
        let mut s = Settings { docs: vec![Doc::new(Path::new("/x/mine.jsonc"), t.into())], gone: Vec::new() };
        s.set(FILES, Some(MANY));
        s.arrange();
        assert_eq!(s.files(), ["zeph.jsonc", "look.jsonc", "odd.jsonc", "web.jsonc"]);
        assert_eq!(s.gone, [Path::new("/x/mine.jsonc")]);
        assert_eq!(s.docs[1].text, "{\n  // how it looks\n  \"look\": {\n    // calm\n    \"theme\": \"Clear\", // or Glass\n    \"accent\": null\n  }\n}\n");
        s.set("web.words", Some("w"));
        s.set("home.count", Some("8"));
        s.set("update.auto", Some("no"));
        assert_eq!(s.files().last().unwrap(), "home.jsonc");
        assert!(s.docs[0].text.contains("// top") && s.docs[0].text.contains("// the end") && s.docs[0].get("update.auto").is_some());
        s.set(FILES, None);
        s.set(KIND, Some(PLAIN));
        s.arrange();
        assert_eq!(s.files(), ["zeph.json"]);
        assert_eq!((s.get("look.theme"), s.get("home.count"), s.gone.len()), (Some("Clear"), Some("8"), 5));
        assert!(!s.docs[0].text.contains("//") && s.docs[0].text.contains("[{\"a\": 1}]"));
    }
}
