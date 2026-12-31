//! Shortcuts: all keys and words, and the other launchers that want them.

use crate::{help, prefs};
use crate::control::ControlApp;
use crate::control::parts::{Anywhere, Below, Control, Do, Group, Row};
use crate::item::{self, About, Icon};
use crate::rivals::{self, Desk, Rival};
use crate::ui::glyphs::Glyph;
use engine::files;
use host::keys::{Code, META_ALONE};
use paint::canvas::Color;

impl ControlApp {
    /// Every key in one place. The key of a tool stands at its page too.
    pub(in crate::control) fn shortcuts(&self) -> Vec<Group> {
        let mut v = Vec::new();
        let far = self.facts.installed && self.keys.known;
        if !self.facts.installed {
            v.push(Group { title: String::new(), rows: vec![Row::line(Glyph::Keyboard, "Keys that work anywhere", "Your desktop can open Zeph with any key once it is installed").button("Install", Do::Install)] });
        } else if far {
            v.push(Group { title: "Zeph".into(), rows: self.main_keys() });
        }
        let hint = match () {
            _ if !far => "",
            _ if self.keys.desk == Desk::Other => "Copy, then paste in your desktop's file",
            _ if self.record.is_some() => "Backspace removes, Esc cancels",
            _ => "Click a key to change it",
        };
        let mut rows = vec![Row::new(hint, "", Control::Heads(far))];
        rows.extend(prefs::modes(&self.set).into_iter().map(|m| self.both_keys(m, far)));
        v.push(Group { title: "Tools".into(), rows });
        let keys = help::KEYS.iter().map(|k| (k.0, k.1)).collect();
        v.push(Group { title: "In every tool".into(), rows: vec![Row::new("", "", Control::None).below(Below::Grid(keys))] });
        let first = help::FIRST.iter().map(|k| (k.0, k.1)).collect();
        v.push(Group { title: "Typed first, in the empty field".into(), rows: vec![Row::new("", "", Control::None).below(Below::Grid(first))] });
        v
    }

    /// Both keys of a tool, side by side.
    fn both_keys(&self, m: &About, far: bool) -> Row {
        let (k, id) = (&self.keys, m.id());
        let any = match () {
            _ if !far => Anywhere::Not,
            _ if k.desk == Desk::Other => Anywhere::Line(rivals::line(&id)),
            _ => Anywhere::Key(id.clone(), k.main(&id)),
        };
        let mut r = Row::new(m.name, "", Control::None);
        r.icon = Some(Icon::Line(m.glyph, m.color));
        if let Anywhere::Key(_, main) = &any {
            r = r.reset(main.is_some(), Do::ClearKey(id.clone()));
            let also = self.also(&id);
            if !also.is_empty() {
                r.note = format!("Also {}", rivals::say(&also));
            }
        }
        r.control = Control::Both(format!("Ctrl+{}", m.key.to_ascii_uppercase()), any);
        r
    }

    /// Keys an action has besides the one that is shown.
    fn also(&self, id: &str) -> Vec<Code> {
        let k = &self.keys;
        let main = k.main(id);
        k.of(id).iter().filter(|c| Some(**c) != main && !k.taken.contains(c)).copied().collect()
    }

    /// The switch of a tool, for lists of them.
    pub(in crate::control) fn tool_row(&self, m: &About) -> Row {
        let k = prefs::switch(m);
        Row::new(m.name, m.what, Control::Switch(k.clone())).reset(!self.on(&k), Do::Reset(vec![k]))
    }

    /// All that is not as it came.
    pub(in crate::control) fn changed(&self) -> Vec<Group> {
        let mut v = Vec::new();
        let mut n = 0;
        for page in &self.pages {
            let mut rows = Vec::new();
            if let Some(m) = page.mode.and_then(|m| m.about()).filter(|m| !self.on(&prefs::switch(m))) {
                rows.push(self.tool_row(m));
            }
            rows.extend(page.prefs.iter().filter(|p| prefs::changed(&self.set, p.key)).map(|p| {
                let mut r = self.row_of(p);
                // Pictures of every choice are for its own page.
                if !matches!(r.below, Below::None) {
                    r.below = Below::None;
                    r.note = prefs::get(&self.set, p.key).to_string();
                    r.buttons.clear();
                }
                r
            }));
            n += rows.len();
            if !rows.is_empty() {
                v.push(Group { title: page.name.into(), rows });
            }
        }
        let mut model_rows = Vec::new();
        for key in [crate::models::OCR_ENABLED, crate::models::STT_ENABLED, crate::models::TTS_ENABLED] {
            if prefs::changed(&self.set, key) {
                if let Some(p) = prefs::pref(key) {
                    model_rows.push(self.row_of(p));
                }
            }
        }
        if !model_rows.is_empty() {
            n += model_rows.len();
            v.push(Group { title: "Models".into(), rows: model_rows });
        }
        let rows: Vec<Row> = self.memory_limits().rows.into_iter().filter(|r| r.reset.is_some()).collect();
        n += rows.len();
        if !rows.is_empty() {
            v.push(Group { title: "Resources".into(), rows });
        }
        let rows: Vec<Row> = self.update().into_iter().flat_map(|g| g.rows).filter(|r| r.reset.is_some()).collect();
        n += rows.len();
        if !rows.is_empty() {
            v.push(Group { title: "Updates".into(), rows });
        }
        if self.keys.known && self.facts.installed && self.keys.desk != Desk::Other {
            // Not the key that opens Zeph: resetting must not lock anyone out.
            let rows: Vec<Row> = item::MODES.iter().map(|m| self.key_row(&m.id(), m.name, "Opens it from anywhere".into(), None)).filter(|r| r.reset.is_some()).collect();
            n += rows.len();
            if !rows.is_empty() {
                v.push(Group { title: "Shortcuts".into(), rows });
            }
        }
        let all = if n == 0 {
            Row::line(Glyph::Check, "Everything is as it came", "What you change in this window is listed here, each with its way back")
        } else {
            let ask = Do::Ask("Put every setting and every shortcut back to how it came? What you copied, kept and installed stays, and so does the key that opens Zeph.".into(), "Reset everything", Box::new(Do::ResetAll));
            let many = if n == 1 { "One thing is".to_string() } else { format!("{n} things are") };
            Row::line(Glyph::Restart, "Reset everything", format!("{many} not as they came. The little arrow after a name puts back just that one").replace("One thing is not as they", "One thing is not as it")).button("Reset everything", ask).red()
        };
        v.insert(0, Group { title: String::new(), rows: vec![all] });
        v
    }

    /// A key that works anywhere, and what changes it.
    pub(in crate::control) fn key_row(&self, id: &str, title: &str, about: String, icon: Option<Glyph>) -> Row {
        let k = &self.keys;
        let main = k.main(id);
        // It came without any key.
        let mut r = Row::new(title, about, Control::None).reset(k.desk != Desk::Other && main.is_some(), Do::ClearKey(id.into()));
        r.icon = icon.map(|g| Icon::Line(g, Color(0xc8f0f2f6)));
        if k.desk == Desk::Other {
            let line = rivals::line(id);
            r.note = format!("Your desktop keeps shortcuts in a file of its own. This goes there: {line}");
            return r.button("Copy", Do::Copy(line));
        }
        let also = self.also(id);
        if !also.is_empty() {
            r.note += &format!(". Also {}", rivals::say(&also));
        }
        let recording = self.record.as_ref().is_some_and(|r| r.id == id);
        r.control = Control::Key(id.into(), main);
        let act = Do::Record(id.into());
        if recording {
            r.note = "Press the keys. Backspace leaves it without one".into();
            return r.button("Cancel", act);
        }
        let r = r.button(if main.is_some() { "Change" } else { "Set" }, act);
        if main.is_some() { r.small(Glyph::Close, Do::ClearKey(id.into())) } else { r }
    }

    pub(in crate::control) fn rival(&self, r: &Rival) -> Row {
        let glyph = if r.panel { Glyph::Grid } else if r.action.is_some() { Glyph::Search } else { Glyph::Apps };
        let mut note = Vec::new();
        if r.panel {
            note.push(rivals::PANEL.to_string());
        }
        match r.bytes {
            Some(b) => note.push(format!("Running, with {} of memory", files::size(b))),
            None if r.stopped => note.push("Stopped".into()),
            None if r.login => note.push("Not running".into()),
            _ => {}
        }
        if r.login {
            note.push("Starts at login".into());
        } else if r.stopped {
            note.push("Kept from starting at login".into());
        }
        if !r.keys.is_empty() {
            note.push(format!("Opens with {}", rivals::say(&r.keys)));
        }
        if !r.taken.is_empty() {
            note.push(format!("Zeph has its {}", rivals::say(&r.taken)));
        }
        let mut row = Row::line(glyph, &r.name, note.join(". "));
        if let Some(a) = &r.action {
            // The menu keeps its other keys, for when it is wanted.
            let keys: Vec<Code> = r.keys.iter().filter(|c| !r.panel || **c == META_ALONE).copied().collect();
            if !r.taken.is_empty() {
                row = row.button("Give back", Do::GiveBack(a.clone()));
            } else if !keys.is_empty() && self.facts.installed {
                row = row.button(if keys.len() == 1 { "Take its key" } else { "Take its keys" }, Do::Claim(a.clone(), keys));
            }
        }
        if r.bytes.is_none() && r.login {
            let ask = format!("Keep {} from starting at login, until you allow it here?", r.name);
            row = row.button("Keep off", Do::Ask(ask, "Keep off", Box::new(Do::Stop(r.name.clone())))).red();
        } else if r.bytes.is_some() {
            let more = if r.login { " It will not start at login any more, until you allow it here." } else { "" };
            row = row.button("Stop", Do::Ask(format!("Stop {}?{more}", r.name), "Stop", Box::new(Do::Stop(r.name.clone())))).red();
        } else if r.stopped {
            row = row.button("Allow again", Do::Allow(r.name.clone()));
        }
        row
    }
}
