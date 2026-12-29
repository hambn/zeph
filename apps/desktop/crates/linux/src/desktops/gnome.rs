//! GNOME: its custom shortcuts and the pages of its Settings.

use engine::apps;
use engine::panels::Panel;
use engine::search::fold;
use host::keys::{ALT, Action, CTRL, Code, MARKS, META, NAMED, SHIFT, Shortcuts, split};
use std::process::{Command, Stdio};

const KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const PLACE: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";

// ---- shortcuts -------------------------------------------------------------

/// As GTK writes it: `<Super>space`.
fn gtk(c: Code) -> Option<String> {
    let (held, key) = split(c);
    let k = match key {
        0x0100_0030..=0x0100_0052 => format!("F{}", key - 0x0100_002f),
        _ => match NAMED.iter().find(|n| n.0 == key) {
            Some(n) => n.2.to_string(),
            None => {
                let c = char::from_u32(key as u32).filter(char::is_ascii_graphic)?;
                MARKS.iter().find(|m| m.0 == c).map_or(c.to_ascii_lowercase().to_string(), |m| m.1.into())
            }
        },
    };
    let names = [(META, "<Super>"), (CTRL, "<Control>"), (ALT, "<Alt>"), (SHIFT, "<Shift>")];
    Some(names.iter().filter(|n| held & n.0 != 0).map(|n| n.1).collect::<String>() + &k)
}

fn from_gtk(t: &str) -> Option<Code> {
    let (mut held, mut rest) = (0, t);
    while let Some((m, r)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        held |= match m.to_lowercase().as_str() {
            "super" | "mod4" => META,
            "control" | "primary" | "ctrl" => CTRL,
            "alt" | "mod1" => ALT,
            "shift" => SHIFT,
            _ => return None,
        };
        rest = r;
    }
    if let Some(n) = NAMED.iter().find(|n| n.2.eq_ignore_ascii_case(rest)) {
        return Some(held | n.0);
    }
    if let Some(m) = MARKS.iter().find(|m| m.1 == rest) {
        return Some(held | m.0 as Code);
    }
    if let Some(n) = rest.strip_prefix('F').and_then(|n| n.parse::<Code>().ok()).filter(|n| (1..=35).contains(n)) {
        return Some(held | (0x0100_002f + n));
    }
    let mut c = rest.chars();
    match (c.next(), c.next()) {
        (Some(c), None) if c.is_ascii_graphic() => Some(held | c.to_ascii_uppercase() as Code),
        _ => None,
    }
}

fn gsettings(args: &[&str]) -> Option<String> {
    let o = Command::new("gsettings").args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// The texts in a list as GLib prints it.
fn texts(t: &str) -> Vec<String> {
    t.split('\'').skip(1).step_by(2).map(String::from).collect()
}

pub struct Keys;

/// GNOME's custom shortcuts, if they can be read.
pub fn shortcuts() -> Option<Keys> {
    gsettings(&["list-keys", KEYS]).is_some().then_some(Keys)
}

fn own(a: &Action) -> String {
    let p = a.program.trim_end_matches(".desktop");
    if a.action == "_launch" { p.to_string() } else { format!("{p}-{}", a.action) }
}

impl Shortcuts for Keys {
    fn desktop(&self) -> &'static str {
        "GNOME"
    }

    fn keys(&mut self, a: &Action) -> Vec<Code> {
        let at = format!("{KEYS}.custom-keybinding:{PLACE}{}/", own(a));
        gsettings(&["get", &at, "binding"]).and_then(|t| from_gtk(t.trim_matches('\''))).into_iter().collect()
    }

    fn set(&mut self, a: &Action, keys: &[Code], run: &str) -> Result<(), String> {
        let id = own(a);
        let place = format!("{PLACE}{id}/");
        let mut all = texts(&gsettings(&["get", KEYS, "custom-keybindings"]).ok_or("GNOME's settings could not be read")?);
        all.retain(|p| *p != place);
        let at = format!("{KEYS}.custom-keybinding:{place}");
        let ok = match keys.first() {
            Some(k) => {
                let k = gtk(*k).ok_or("GNOME needs a key along with it")?;
                all.push(place);
                [("name", a.title()), ("command", run), ("binding", k.as_str())].iter().all(|(n, v)| gsettings(&["set", &at, n, v]).is_some())
            }
            None => gsettings(&["reset-recursively", &at]).is_some(),
        };
        let list = format!("[{}]", all.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
        if ok && gsettings(&["set", KEYS, "custom-keybindings", &list]).is_some() { Ok(()) } else { Err("GNOME did not take it".into()) }
    }
}

// ---- settings pages --------------------------------------------------------

/// GNOME's Settings has a hidden desktop file for each of its pages.
pub fn panels() -> Vec<Panel> {
    apps::load().iter().filter(|a| a.hidden && a.id.starts_with("gnome-") && a.id.ends_with("-panel")).map(from_app).collect()
}

fn from_app(a: &apps::App) -> Panel {
    Panel {
        id: a.id.clone(),
        title: fold(&a.name),
        text: fold(&a.comment),
        other: a.keywords.split([' ', ';']).map(fold).filter(|w| !w.is_empty()).collect(),
        icon: a.icon.clone(),
        group: "Settings".into(),
        line: apps::command_line(a, &a.exec, &[]).into_iter().next().unwrap_or_default(),
        place: (0, String::new()),
        about: a.comment.clone(),
        name: a.name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speaks_gtk() {
        for c in [META | 0x20, CTRL | ALT | 0x4b, SHIFT | CTRL | 0x0100_0033, ALT | ',' as Code] {
            assert_eq!(from_gtk(&gtk(c).unwrap()), Some(c), "{}", gtk(c).unwrap());
        }
        assert_eq!(gtk(META | 0x20).as_deref(), Some("<Super>space"));
        assert_eq!(gtk(META | 0x0100_0021), None);
        assert_eq!(texts("['/a/', '/b/']"), ["/a/", "/b/"]);
        assert!(texts("@as []").is_empty());
    }
}
