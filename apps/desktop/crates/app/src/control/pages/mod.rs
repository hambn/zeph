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
use crate::models::{CHOSEN, CLIPBOARD_MODELS, ON};
use crate::prefs::{self, Kind, Page, Pref};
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

    /// Partition a page's settings into clean, logically separated sections.
    fn prefs_groups(&self, page: &Page) -> Vec<Group> {
        let mut v = Vec::new();
        let row_by = |key: &str| page.prefs.iter().find(|p| p.key == key).map(|p| self.row_of(p));
        let pick = |keys: &[&str]| -> Vec<Row> { keys.iter().filter_map(|k| row_by(k)).collect() };

        if let Some(mode) = page.mode {
            // 1. Every tool starts with a separate "Controls" section for shortcuts & keywords.
            let mut controls = Vec::new();
            if let Some(m) = mode.about() {
                controls.push(Row::new("Shortcut", "While Zeph is open", Control::Keys(format!("Ctrl+{}", m.key.to_ascii_uppercase()))));
                if self.keys.known && self.installed {
                    controls.push(self.key_row(&m.id(), "Key of its own", "Opens it from anywhere".into(), None));
                }
            }
            controls.extend(page.prefs.iter().filter(|p| p.key.ends_with(".words")).map(|p| self.row_of(p)));
            if !controls.is_empty() {
                v.push(Group { title: "Controls".into(), rows: controls });
            }

            // 2. Tool-specific sections below Controls.
            match mode {
                Mode::Files => {
                    let ocr_keys = ["files.pictures", "files.ocr_when", "files.ocr_kinds", "files.video_ocr"];
                    let search_order = ["files.home", "files.inside", "files.details", "files.refresh", "files.skip"];
                    let mut search_rows = pick(&search_order);
                    search_rows.extend(
                        page.prefs
                            .iter()
                            .filter(|p| !p.key.ends_with(".words") && !ocr_keys.contains(&p.key) && !search_order.contains(&p.key))
                            .map(|p| self.row_of(p)),
                    );
                    if !search_rows.is_empty() {
                        v.push(Group { title: "Search and indexing".into(), rows: search_rows });
                    }

                    let ocr_rows = if !self.on(crate::models::OCR_ENABLED) {
                        vec![Row::new("OCR is disabled", "Turn OCR back on in Models → OCR to use it here", Control::None).button("Open Models", Do::Go(Nav::Models))]
                    } else {
                        let mut rows = pick(&["files.pictures"]);
                        if self.on(ON) {
                            rows.extend(pick(&["files.ocr_when", "files.ocr_kinds", "files.video_ocr"]));
                            rows.extend(self.tool_model_rows(CHOSEN));
                        }
                        rows
                    };
                    if !ocr_rows.is_empty() {
                        v.push(Group { title: "OCR".into(), rows: ocr_rows });
                    }
                }
                Mode::Clipboard => {
                    let ocr_keys = ["clipboard.ocr"];
                    let mut history_rows: Vec<Row> = page
                        .prefs
                        .iter()
                        .filter(|p| !p.key.ends_with(".words") && !ocr_keys.contains(&p.key))
                        .map(|p| self.row_of(p))
                        .collect();
                    if !history_rows.is_empty() {
                        v.push(Group { title: "History".into(), rows: std::mem::take(&mut history_rows) });
                    }

                    let ocr_rows = if !self.on(crate::models::OCR_ENABLED) {
                        vec![Row::new("OCR is disabled", "Turn OCR back on in Models → OCR to use it here", Control::None).button("Open Models", Do::Go(Nav::Models))]
                    } else {
                        let mut rows = pick(&["clipboard.ocr"]);
                        if self.on("clipboard.ocr") {
                            rows.extend(self.tool_model_rows(CLIPBOARD_MODELS));
                        }
                        rows
                    };
                    if !ocr_rows.is_empty() {
                        v.push(Group { title: "OCR".into(), rows: ocr_rows });
                    }
                }
                _ => {
                    let rest: Vec<Row> = page.prefs.iter().filter(|p| !p.key.ends_with(".words") && !p.key.ends_with(".models")).map(|p| self.row_of(p)).collect();
                    if !rest.is_empty() {
                        let title = match mode {
                            Mode::Apps | Mode::Web | Mode::Maths | Mode::System => "Search",
                            Mode::Windows => "Display and search",
                            Mode::Translate => "Translation",
                            Mode::Dictionary => "Lookup",
                            Mode::Convert => "Currency",
                            Mode::Playing => "Media",
                            Mode::Stt => "Capture",
                            _ => "Options",
                        };
                        v.push(Group { title: title.into(), rows: rest });
                    }
                }
            }

            if let Some(f) = tools::of(mode) {
                v.extend(f.settings(self));
            }
        } else {
            let sections: &[(&str, &[&str])] = match page.name {
                "First page" => &[
                    ("Layout", &["home.layout", "home.hint", "home.heads"]),
                    ("The list", &["home.recent", "home.list", "home.kinds", "home.count", "home.times"]),
                    ("Suggestions", &["home.suggest", "home.icons", "home.names", "home.order", "home.first", "home.never"]),
                    ("Cards and buttons", &["home.ideas", "home.from", "home.power", "home.buttons"]),
                    ("Behaviour", &["home.resume", "home.keywords", "home.commands"]),
                ],
                "Style and colours" => &[
                    ("Appearance", &["look.style", "look.theme"]),
                    ("Accent", &["look.accent", "look.own"]),
                    ("Glass and blur", &["look.blur", "look.through"]),
                ],
                "Window" => &[
                    ("Position and size", &["window.place", "window.gap", "window.size"]),
                    ("Shape and feel", &["window.corners", "window.parts", "window.outline", "window.shadow", "window.mark", "window.motion"]),
                ],
                "Text" => &[("Typography", &["text.font", "text.size", "text.heavy", "text.signs"])],
                _ => &[],
            };
            let mut placed = Vec::new();
            for (title, keys) in sections {
                let rows = pick(keys);
                if !rows.is_empty() {
                    placed.extend_from_slice(keys);
                    v.push(Group { title: (*title).into(), rows });
                }
            }
            let rest: Vec<Row> = page.prefs.iter().filter(|p| !placed.contains(&p.key)).map(|p| self.row_of(p)).collect();
            if !rest.is_empty() {
                v.push(Group { title: if v.is_empty() { String::new() } else { "Other".into() }, rows: rest });
            }
        }

        let changed: Vec<String> = page.keys().into_iter().filter(|k| prefs::changed(&self.set, k)).collect();
        if !changed.is_empty() {
            let n = if changed.len() == 1 { "One thing is".to_string() } else { format!("{} things are", changed.len()) };
            v.push(Group { title: String::new(), rows: vec![Row::new("Back to normal", format!("{n} changed on this page"), Control::None).button("Reset", Do::Reset(changed))] });
        }
        v
    }

    /// What the chosen page holds.
    pub fn groups(&self) -> Vec<Group> {
        match self.at {
            Nav::Prefs(i) => self.prefs_groups(&self.pages[i]),
            Nav::Installed => self.installed_groups(),
            Nav::Storage => self.storage_groups(),
            Nav::Models => self.models_page_for(engine::models::OCR),
            Nav::SttModels => self.models_page_for(engine::models::STT),
            Nav::TtsModels => self.models_page_for(engine::models::TTS),
            Nav::Browse => self.browse_search_rows(),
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
