//! Zeph itself: installing it, its launcher and its keys.

use crate::desk;
use crate::control::ControlApp;
use crate::control::parts::{Control, Do, Group, Nav, Row};
use crate::item::Icon;
use crate::rivals;
use crate::here::{KEYS_NEED_IT, setup};
use crate::ui::glyphs::Glyph;
use engine::net::releases::numbers;
use engine::{dirs, files};
use host::keys::{Code, META_ALONE};
use paint::canvas::Color;

impl ControlApp {
    pub(in crate::control) fn setup(&self) -> Vec<Group> {
        let f = &self.facts;
        let mut first = Vec::new();
        first.push(match (&f.other, f.installed) {
            (_, false) => Row::line(Glyph::Download, "Not installed yet", "Adds Zeph to your applications, for you alone, and starts it at login").button("Install", Do::Install),
            (Some(v), _) => {
                let mine = crate::update::VERSION;
                let t = if v == mine { format!("Another build of {v} is installed") } else { format!("Version {v} is installed") };
                Row::line(Glyph::Download, t, format!("This file holds {mine}, and can take its place. Your settings and history stay.")).button(if numbers(v) < numbers(mine) { "Update" } else { "Use this one" }, Do::Install)
            }
            _ if f.package.is_some() => Row::line(Glyph::Check, "Installed", "By a package of your system, for everyone who uses this computer"),
            _ => Row::line(Glyph::Check, "Installed", format!("In {}, for you alone", dirs::short(&setup::home_of_program().parent().unwrap_or(std::path::Path::new("/")).to_string_lossy()))).button("Repair", Do::Install),
        });
        if f.installed {
            first.push(Row::line(Glyph::Restart, "Updates", "See what is new, and put it in place").button("Open", Do::Go(Nav::Update)));
        }
        let mut v = vec![Group { title: String::new(), rows: first }];
        if f.installed {
            v.push(Group { title: "Zeph Launcher".into(), rows: self.launcher() });
        }
        if f.installed && self.keys.known {
            v.push(Group { title: "Keys".into(), rows: self.main_keys() });
        }
        if self.keys.known {
            let mut rows: Vec<Row> = self.keys.rivals.iter().map(|r| self.rival(r)).collect();
            if rows.is_empty() {
                rows.push(Row::line(Glyph::Check, "No other launcher is running", "And none starts at login"));
            }
            v.push(Group { title: "Other launchers".into(), rows });
        }
        if f.installed {
            let ask = Do::Ask("Remove Zeph? Keys it took go back, and launchers it stopped may start again.".into(), "Remove", Box::new(Do::Remove));
            let all = Do::Ask(format!("Remove Zeph and everything it kept? Clipboard history, what it learned and the models it fetched are deleted for good. Settings and extensions go to the {}.", engine::files::BIN), "Remove everything", Box::new(Do::RemoveAll));
            v.push(Group {
                title: "Remove".into(),
                rows: vec![
                    Row::line(Glyph::Trash, "Remove Zeph", if f.package.is_some() { "Removes the package, for which your system asks for a password. Your settings and history stay." } else { "Takes it out of your applications and ends it. Your settings and history stay." }).button("Remove", ask).red(),
                    Row::line(Glyph::Trash, "Remove everything", "Also settings, extensions, history and models, then closes this window").button("Remove all", all).red(),
                ],
            });
        }
        v
    }

    /// The launcher: open it, stop it, and whether it waits in the background.
    pub(in crate::control) fn launcher(&self) -> Vec<Row> {
        let f = &self.facts;
        let state = match f.memory {
            Some(m) if f.stay => Row::line(Glyph::Bolt, "Ready in the background", format!("Uses {} of memory while it waits", files::size(m))).button("Stop", Do::Quit),
            Some(m) => Row::line(Glyph::Bolt, "Running", format!("Uses {} of memory until it closes", files::size(m))).button("Stop", Do::Quit),
            None if f.stay => Row::line(Glyph::Bolt, "Not running", "The first opening will take a moment longer").button("Start", Do::Start),
            None => Row::line(Glyph::Bolt, "Not running", "It starts when you open it, and ends when you close it"),
        };
        let about = if !KEYS_NEED_IT {
            "Opens at once and keeps your clipboard history. Off, it takes nothing while closed"
        } else if f.stay {
            "Opens at once, keeps your clipboard history and hears its keys. Off, it takes nothing while closed"
        } else {
            "Without it no key opens Zeph, only its entry among your applications does"
        };
        let stay = Row::new("Stay in the background", about, Control::Turn(Do::Stay, f.stay)).reset(!f.stay, Do::Stay);
        let mut rows = vec![state.button("Open", Do::Show), stay];
        if f.stay {
            rows.push(Row::new("Start at login", "So that it opens at once from the first time on", Control::Turn(Do::Login, f.login)).reset(!f.login, Do::Login));
        }
        for (r, glyph) in rows.iter_mut().skip(1).zip([Glyph::Bolt, Glyph::Power]) {
            r.icon = Some(Icon::Line(glyph, Color(0xc8f0f2f6)));
        }
        rows
    }

    /// The keys that open it, and whether it is the launcher of the desktop.
    pub(in crate::control) fn main_keys(&self) -> Vec<Row> {
        let mut rows = vec![self.key_row(rivals::OPEN, "Open Zeph", "Opens and closes the launcher from anywhere".into(), Some(Glyph::Keyboard))];
        if self.keys.desk.gives_its_keys() {
            // About as long either way, so that the switch stays under the pointer.
            let on = self.keys.is_default();
            let about = if on {
                let back = |c: &Code| *c == META_ALONE || self.keys.rivals.iter().any(|r| r.taken.contains(c));
                let mut all: Vec<Code> = self.keys.of(rivals::OPEN).iter().filter(|c| back(c)).copied().collect();
                all.sort_by_key(|c| *c != META_ALONE);
                format!("Opens with {}. Turned off, each of them goes back to where it was.", rivals::say(&all))
            } else {
                format!("{} Turned off, each of them goes back to where it was.", rivals::DEFAULT)
            };
            let mut d = Row::new("Default launcher", about, Control::Turn(Do::Default, on)).reset(on, Do::Default);
            d.icon = Some(Icon::Line(Glyph::Star, Color(0xc8f0f2f6)));
            rows.push(d);
        }
        if desk::system().shortcut_page().is_some() {
            rows.push(Row::line(Glyph::Gear, "In your desktop", "The keys of Zeph stand in the settings of your desktop as well").button("Open", Do::Shortcuts));
        }
        rows
    }
}
