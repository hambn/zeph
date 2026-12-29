//! What the user chose, in one file that can also be edited by hand.

use crate::dirs;
use std::path::PathBuf;
use std::time::SystemTime;

/// `key = value` lines. What is not known here is kept as it stands, notes
/// included, so that an older program never loses a newer one's choices.
#[derive(Default, Clone, Debug)]
pub struct Settings {
    lines: Vec<String>,
}

pub fn folder() -> PathBuf {
    dirs::chosen()
}

pub fn file() -> PathBuf {
    folder().join("settings")
}

/// How keys began in earlier versions, and how they begin now.
const RENAMED: &[(&str, &str)] = &[("look.motion", "window.motion"), ("media.", "playing.")];

fn split(l: &str) -> Option<(&str, &str)> {
    let l = l.trim();
    if l.starts_with('#') {
        return None;
    }
    l.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

impl Settings {
    pub fn load() -> Settings {
        Settings::read(&std::fs::read_to_string(file()).unwrap_or_default())
    }

    pub fn read(t: &str) -> Settings {
        let new = |l: &str| {
            let old = split(l).and_then(|(k, v)| RENAMED.iter().find_map(|(from, to)| Some(format!("{to}{} = {v}", k.strip_prefix(from)?))));
            old.unwrap_or_else(|| l.to_string())
        };
        Settings { lines: t.lines().map(new).collect() }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.lines.iter().rev().filter_map(|l| split(l)).find(|l| l.0 == key).map(|l| l.1)
    }

    /// Whether anything was set whose key begins so.
    pub fn any(&self, start: &str) -> bool {
        self.lines.iter().any(|l| split(l).is_some_and(|l| l.0.starts_with(start)))
    }

    /// `None` goes back to what the program would do by itself.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        let at = self.lines.iter().position(|l| split(l).is_some_and(|l| l.0 == key));
        self.lines.retain({
            let mut i = 0;
            move |l| {
                i += 1;
                Some(i - 1) == at || split(l).is_none_or(|l| l.0 != key)
            }
        });
        let line = value.map(|v| format!("{key} = {}", v.replace(['\n', '\r'], " ")));
        match (at, line) {
            (Some(i), Some(l)) => self.lines[i] = l,
            (Some(i), None) => {
                self.lines.remove(i);
            }
            (None, Some(l)) => self.lines.push(l),
            (None, None) => {}
        }
    }

    /// Take what another has and this one does not.
    pub fn fill(&mut self, from: &Settings) {
        let more = from.lines.iter().filter(|l| split(l).is_none_or(|(k, _)| self.get(k).is_none())).cloned().collect::<Vec<_>>();
        self.lines.splice(0..0, more);
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|l| format!("{l}\n")).collect()
    }

    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(folder())?;
        dirs::write(&file(), self.text().as_bytes())
    }
}

/// When the file was last written, to notice changes made elsewhere.
pub fn stamp() -> Option<SystemTime> {
    std::fs::metadata(file()).and_then(|m| m.modified()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_what_it_does_not_know() {
        let mut s = Settings::read("# mine\nlook.theme = Clear\nodd line\nnew.thing=1\nlook.theme = Midnight\n");
        assert_eq!(s.get("look.theme"), Some("Midnight"));
        s.set("look.theme", Some("Glass"));
        s.set("web.on", Some("no"));
        assert_eq!(s.text(), "# mine\nlook.theme = Glass\nodd line\nnew.thing=1\nweb.on = no\n");
        s.set("web.on", None);
        assert_eq!(Settings::read("media.on=no\nlook.motion = None").text(), "playing.on = no\nwindow.motion = None\n");
        s.set("nothing", None);
        assert_eq!(s.get("web.on"), None);
        assert!(s.text().contains("new.thing=1"));
        s.fill(&Settings::read("# old\nlook.theme = Clear\nweb.on = no\n"));
        assert_eq!(s.text(), "# old\nweb.on = no\n# mine\nlook.theme = Glass\nodd line\nnew.thing=1\n");
    }
}
