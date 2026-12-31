//! What the user chose, in JSON that can also be edited by hand: one file, or
//! as many as they like.

mod doc;
mod place;

pub use doc::{quoted, written};
pub use place::{folder, move_to, settle, settled, source, stamp, usual};

use doc::{Doc, Notes};
use std::io::{Error, Result};
use std::path::Path;
use std::sync::OnceLock;

/// Every `.json` and `.jsonc` file in the folder, by name: what a later one
/// says counts. What is not known here is kept as it stands, notes included,
/// so that an older program never loses a newer one's choices.
#[derive(Default, Clone, Debug)]
pub struct Settings {
    docs: Vec<Doc>,
}

/// What only the settings themselves know of their keys.
pub struct Keys {
    /// Whether a value is a list, with commas in between.
    pub list: fn(&str) -> bool,
    /// Whether names that begin so are ours, to leave alone the files that
    /// aren't. `look` is, `dependencies` is not.
    pub ours: fn(&str) -> bool,
    /// One line that says what a key is for.
    pub says: fn(&str) -> Option<String>,
}

pub static KEYS: OnceLock<Keys> = OnceLock::new();

/// The file for what is in no other yet, and what it was called for a while.
const MAIN: &str = "settings.jsonc";
const MAINS: &[&str] = &["settings", "zeph"];
const HEAD: &str = "// The settings of Zeph. Change them here or in Zeph itself, it is the same.\n// All there is to set, with what each can be: zeph config\n";

/// How keys began in the versions that wrote lines, and how they begin now.
const RENAMED: &[(&str, &str)] = &[("look.motion", "window.motion"), ("media.", "playing.")];
/// What said how many files there are, before that was up to the files.
const PAST: &[&str] = &["config.files", "config.kind"];

fn stem(p: &Path) -> &str {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("")
}

fn group(key: &str) -> &str {
    key.split('.').next().unwrap_or(key)
}

fn is_list(key: &str) -> bool {
    KEYS.get().is_some_and(|k| (k.list)(key))
}

/// The note that Zeph itself writes above a key.
fn says(key: &str) -> Option<String> {
    KEYS.get().and_then(|k| (k.says)(key)).map(|t| format!("// {t}"))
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
            if let Some(d) = s.docs.iter_mut().rfind(|d| d.get(&key).is_some()).filter(|_| !above.is_empty()) {
                d.note(&key, &Notes { above: std::mem::take(&mut above), beside: None });
            }
        }
        s
    }

    /// One file, whose text this is.
    pub fn of(t: &str) -> Settings {
        Settings { docs: vec![Doc::new(Path::new(MAIN), t.into())] }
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
            for d in &mut self.docs {
                if let Some(l) = says(key) {
                    d.unnote(key, &l);
                }
                d.drop(key);
            }
            return;
        };
        if self.get(key) == Some(v) {
            return;
        }
        let had = self.docs.iter().rposition(|d| d.get(key).is_some());
        let i = had.unwrap_or_else(|| self.place(key));
        self.docs[i].set(key, v, is_list(key));
        if had.is_none() {
            self.docs[i].say(key);
        }
    }

    /// Whether someone wrote a note about a key, who would miss the line.
    pub fn is_noted(&self, key: &str) -> bool {
        let own = says(key).map(|l| Notes { above: vec![l], beside: None });
        self.docs.iter().filter(|d| d.get(key).is_some()).map(|d| d.notes(key)).any(|n| n != Notes::default() && Some(n) != own)
    }

    /// The file for something new: where the like of it is, or the main one.
    fn place(&mut self, key: &str) -> usize {
        let alike = self.docs.iter().rposition(|d| d.all.iter().any(|m| group(&m.key) == group(key)));
        let main = |s: &Settings| MAINS.iter().find_map(|n| s.docs.iter().position(|d| stem(&d.path) == *n));
        alike.or_else(|| main(self)).unwrap_or_else(|| {
            self.docs.push(Doc::new(Path::new(MAIN), format!("{HEAD}{{\n}}\n")));
            self.docs.len() - 1
        })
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
    fn leaves_the_files_as_someone_arranged_them() {
        let doc = |name: &str, t: &str| Doc::new(Path::new(name), t.into());
        let look = "{\n  \"look\": {\n    \"theme\": \"Clear\",\n    \"accent\": \"Blue\"\n  }\n}\n";
        let mut s = Settings { docs: vec![doc("a.json", look), doc("b.jsonc", "{ \"web\": { \"on\": false } }")] };
        s.set("look.blur", Some("On"));
        s.set("look.theme", Some("Glass"));
        s.set("web.on", Some("yes"));
        s.set("home.count", Some("8"));
        assert_eq!(s.files(), ["a.json", "b.jsonc", "settings.jsonc"]);
        assert_eq!(s.docs[0].text, look.replace("Clear", "Glass").replace("\"Blue\"", "\"Blue\",\n    \"blur\": \"On\""));
        assert_eq!(s.docs[1].text, "{ \"web\": { \"on\": true } }");
        assert!(s.docs[2].text.starts_with(HEAD) && s.get("home.count") == Some("8"));
    }

    #[test]
    fn says_what_a_key_is_for() {
        let _ = KEYS.set(Keys { list: |_| false, ours: |_| true, says: |k| k.starts_with("said.").then(|| format!("About {k}")) });
        let doc = |name: &str, t: &str| Settings { docs: vec![Doc::new(Path::new(name), t.into())] };
        let mut s = doc("settings.jsonc", "{\n  \"said\": {\n    // mine\n    \"a\": 1\n  }\n}\n");
        s.set("said.b", Some("2"));
        s.set("said.a", Some("3"));
        s.set("other", Some("4"));
        assert_eq!(s.docs[0].text, "{\n  \"said\": {\n    // mine\n    \"a\": 3,\n    // About said.b\n    \"b\": 2\n  },\n  \"other\": 4\n}\n");
        // Its own line is nobody's note, and goes with what it is about.
        assert!(s.is_noted("said.a") && !s.is_noted("said.b"));
        s.set("said.b", None);
        assert_eq!(s.docs[0].text, "{\n  \"said\": {\n    // mine\n    \"a\": 3\n  },\n  \"other\": 4\n}\n");
        // Never where it would break the file for others.
        let mut s = doc("settings.json", "{\n}\n");
        s.set("said.b", Some("2"));
        assert_eq!(s.docs[0].text, "{\n  \"said\": {\n    \"b\": 2\n  }\n}\n");
    }
}
