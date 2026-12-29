//! The pages, and the rows they share.

mod about;
mod data;
mod extensions;
pub(super) mod load;
mod setup;
mod shortcuts;
pub(super) mod update;

use super::ControlApp;
use super::parts::{Below, Control, Do, Group, Nav, Row};
use crate::item::Mode;
use crate::prefs::{self, Kind, Pref};
use crate::tools;

impl ControlApp {
    pub(in crate::control) fn row_of(&self, p: &'static Pref) -> Row {
        let control = match p.kind {
            Kind::Switch => Control::Switch(p.key.into()),
            Kind::Choice(_) if matches!(p.key, "home.layout" | "look.style" | "look.theme" | "look.accent" | "window.place") => Control::None,
            Kind::Choice(_) | Kind::Found(_) => Control::Pick(p),
            Kind::Text(hint) => Control::Text(p.key.into(), hint),
            Kind::Many(_) => Control::None,
        };
        let mut r = Row::new(p.name, p.about, control).reset(prefs::changed(&self.set, p.key), Do::Reset(vec![p.key.into()]));
        match p.kind {
            Kind::Many(of) => {
                let all = self.there(p.key, of());
                let off = all.iter().filter(|n| prefs::off(&self.set, p.key, n)).count();
                r = if off == 0 { r.button("All off", Do::All(p.key, false)) } else { r.button("All on", Do::All(p.key, true)) };
                r.below = Below::Many(p.key, all);
            }
            _ if p.key == "home.layout" => r.below = Below::Layouts,
            _ if p.key == "look.style" => r.below = Below::Styles,
            _ if p.key == "window.place" => r.below = Below::Places,
            _ if p.key == "look.theme" => r.below = Below::Themes,
            _ if p.key == "look.accent" => r.below = Below::Accents,
            _ => {}
        }
        if p.key == "home.buttons" {
            let cannot: Vec<String> = ["Sleep", "Hibernate"].iter().filter(|n| self.session.cannot(n)).map(|n| n.to_lowercase()).collect();
            if !cannot.is_empty() {
                r.note = format!("{}. This computer cannot {}", p.about, cannot.join(" or "));
            }
        }
        // What is chosen but belongs to a tool that is off.
        let gone = match (p.key, prefs::get(&self.set, p.key)) {
            ("home.power", _) if self.on(p.key) => Some((Mode::Session, "there are none")),
            ("home.list", "What you copied") => Some((Mode::Clipboard, "the list holds recent things")),
            ("home.list", "Library") => Some((Mode::Library, "the list holds recent things")),
            _ => None,
        };
        if let Some((m, so)) = gone.filter(|g| !self.has(g.0)) {
            r.warn = format!("{} is turned off, so {so}", m.about().map_or("", |m| m.name));
        }
        // An address means nothing until its service is the one in use.
        let service = match p.key {
            "translate.server" => Some(("translate.service", "LibreTranslate")),
            "web.server" => Some(("web.results", "SearXNG")),
            _ => None,
        };
        if let Some((k, v)) = service {
            if prefs::get(&self.set, k) == v && prefs::get(&self.set, p.key).is_empty() {
                r.warn = format!("{v} cannot be used without it");
            }
        }
        if p.key.ends_with(".words") {
            if let Some((w, m)) = prefs::list(&self.set, p.key).into_iter().find_map(|w| Some((w, self.owner(w, p.key)?))) {
                r.warn = format!("“{w}” also belongs to {m}");
            }
        }
        r
    }

    /// Whether a tool is on, and there on this system.
    fn has(&self, m: Mode) -> bool {
        prefs::modes(&self.set).iter().any(|x| x.mode == m)
    }

    /// Which of these can be had on this computer and with what is turned on.
    /// The rest is not offered, but stays as it was chosen.
    pub(in crate::control) fn there(&self, key: &str, mut names: Vec<String>) -> Vec<String> {
        names.retain(|n| match (key, n.as_str()) {
            ("home.buttons", "Clipboard") | ("home.from", "What was copied") => self.has(Mode::Clipboard),
            ("home.from", "What is playing") => self.has(Mode::Playing),
            ("home.kinds", "System Settings") => self.has(Mode::System),
            ("home.buttons", n) => !self.session.cannot(n),
            _ => true,
        });
        names
    }

    /// The other tool that a keyword belongs to.
    pub(in crate::control) fn owner(&self, word: &str, but: &str) -> Option<&'static str> {
        prefs::modes(&self.set).into_iter().find(|m| {
            let k = format!("{}.words", m.id());
            k != but && prefs::list(&self.set, &k).iter().any(|w| w.eq_ignore_ascii_case(word))
        }).map(|m| m.name)
    }

    /// What the chosen page holds.
    pub fn groups(&self) -> Vec<Group> {
        match self.at {
            Nav::Prefs(i) => {
                let page = &self.pages[i];
                let mut rows: Vec<Row> = page.prefs.iter().map(|p| self.row_of(p)).collect();
                let mut v = Vec::new();
                if let Some(m) = page.mode.and_then(|m| m.about()) {
                    if self.keys.known && self.installed {
                        rows.insert(0, self.key_row(&m.id(), "Key of its own", "Opens it from anywhere".into(), None));
                    }
                    rows.insert(0, Row::new("Shortcut", "While Zeph is open", Control::Keys(format!("Ctrl+{}", m.key.to_ascii_uppercase()))));
                }
                v.push(Group { title: String::new(), rows });
                if let Some(f) = page.mode.and_then(tools::of) {
                    v.extend(f.settings(self));
                }
                let changed: Vec<String> = page.keys().into_iter().filter(|k| prefs::changed(&self.set, k)).collect();
                if !changed.is_empty() {
                    let n = if changed.len() == 1 { "One thing is".to_string() } else { format!("{} things are", changed.len()) };
                    v.push(Group { title: String::new(), rows: vec![Row::new("Back to normal", format!("{n} changed on this page"), Control::None).button("Reset", Do::Reset(changed))] });
                }
                v
            }
            Nav::Extensions => self.extensions(),
            Nav::Setup => self.setup(),
            Nav::Shortcuts => self.shortcuts(),
            Nav::Load => self.load(),
            Nav::Changed => self.changed(),
            Nav::Data => self.data(),
            Nav::Update => self.update(),
            Nav::About => self.about(),
        }
    }
}
