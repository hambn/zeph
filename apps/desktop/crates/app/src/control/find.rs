//! The search of the window. It finds the pages, what stands on each of them,
//! the keys, what the guides say and things to type.

use super::{Anywhere, Below, Control, ControlApp, Do, FIND, Group, Nav, Row};
use crate::{tools, help};
use crate::control::view::{self, nav_face};
use crate::item::{Act, MODES, Mode};
use crate::prefs::{self, Kind};
use crate::ui::doc::Block;
use host::keys as shortcuts;

/// What the guide of a tool says, line by line.
pub struct Guide {
    mode: Mode,
    lines: Vec<String>,
}

/// One line of what a search lists.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// A word over what follows.
    Part(&'static str),
    /// A page. What was found on it stands under it.
    Page(Nav),
    /// A row of that page, by its name.
    Row(Nav, String),
    /// One of a table of keys: what it does, and the key.
    Key(Nav, String, String),
    /// How the tool of that page works.
    Guide(Nav, Mode),
    /// Something to type in the launcher.
    Try(&'static str),
}

/// Small letters, and one spelling.
fn plain(t: &str) -> String {
    t.to_lowercase().replace("colour", "color")
}

/// Other words for what a page is about.
fn page_words(n: Nav, name: &str) -> &'static str {
    match n {
        Nav::Setup => "install setup repair uninstall remove launcher background autostart",
        Nav::Shortcuts => "hotkeys keybindings keyboard",
        Nav::Installed => "installed models voice OCR speech",
        Nav::Storage => "model storage folders updates",
        Nav::Models => "models ml ai machine learning ocr enable disable downloaded recommended neural network",
        Nav::SttModels => "models stt speech to text voice transcribe dictate telegram tinyasr microphone enable disable downloaded recommended",
        Nav::TtsModels => "models tts text to speech voice speak read aloud piper neural enable disable downloaded recommended",
        Nav::Browse => "browse marketplace store appstore models huggingface hugging face modelscope github tinyasr piper paddleocr search download compatible onnx",
        Nav::Extensions => "plugins addons add-ons scripts",
        Nav::Load => "memory ram processor cpu disk usage performance speed",
        Nav::Data => "privacy history clipboard cache forget clear delete backup settings file json jsonc config dotfiles folders models path location move",
        Nav::Update => "version upgrade release automatic channel beta nightly stable",
        Nav::About => "version license licence network privacy source code github bug issue report",
        Nav::Changed => "restore default undo",
        Nav::Prefs(_) => match name {
            "Style and colours" => "appearance look theme dark light accent",
            "First page" => "home start layout left right side column move position actions",
            "Window" => "appearance size position corners",
            "Text" => "appearance font",
            _ => "",
        },
    }
}

/// Other words for what a setting is about.
fn setting_words(key: &str) -> &'static str {
    match key {
        "home.layout" => "left right side column panel move position place order swap actions",
        "home.resume" => "resume continue remember last state reopen restore session",
        "home.suggest" => "actions",
        "files.pictures" => "ocr text recognition images photos screenshots videos films frames fps sampling adaptive scans scanned pdf word office epub types read recognize",
        "files.ocr_when" => "ocr background indexing active open idle files only when",
        "files.ocr_kinds" => "ocr pictures videos pdf documents word powerpoint excel epub",
        "files.video_ocr" => "ocr video film frames fps sampling adaptive",
        "memory.idle" => "ram memory limit hard cap closed idle background 10mb cgroup",
        "memory.active" => "ram memory limit hard cap open active unlimited",
        "update.models" => "ocr models automatic",
        "update.channel" => "channel beta stable nightly early preview",
        "home.power" | "home.buttons" => "actions power session",
        _ => "",
    }
}

/// The lines of a guide that can be found.
fn said(page: Vec<Block>) -> Vec<String> {
    let lines = |b| match b {
        Block::Text(t) | Block::Note(t) => vec![t],
        Block::Keys(v) => v.into_iter().map(|(k, t)| format!("{k}: {t}")).collect(),
        Block::Tries(v) => v.into_iter().map(|(t, n, _)| format!("“{t}”: {n}")).collect(),
        _ => Vec::new(),
    };
    page.into_iter().flat_map(lines).collect()
}

impl ControlApp {
    /// A search looks into every page, so what they hold is read when it
    /// begins, and not before.
    pub fn gather(&mut self) {
        if self.sought().is_empty() {
            self.guides.clear();
        } else if self.guides.is_empty() {
            self.look_up();
            self.check_facts();
            self.guides = MODES.iter().map(|m| Guide { mode: m.mode, lines: said(help::page(&self.set, true, m.mode)) }).collect();
        }
    }

    /// What the search lists on the left: pages that are called so first, then
    /// those that are about it, those that hold it and those whose guide speaks
    /// of it.
    pub fn found(&self) -> Vec<Found> {
        let sought = plain(&self.sought());
        if sought.is_empty() {
            return Vec::new();
        }
        let has = |t: &str| {
            let t = plain(t);
            sought.split_whitespace().filter(|w| t.contains(w)).count()
        };
        let all = sought.split_whitespace().count();
        let fits = |t: &str| has(t) == all;

        let (mut called, mut named, mut holding, mut explained) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for &n in &self.nav {
            let name = nav_face(self, n).0;
            let mode = match n {
                Nav::Prefs(i) => self.pages[i].mode,
                _ => None,
            };
            let about = mode.and_then(|m| m.about());
            let mut under = Vec::new();
            for (more, r) in self.rows_of(n) {
                // The row that switches a tool is the top of its page.
                if matches!(r.control, Control::Heads(_)) || r.title == name {
                    continue;
                }
                // Something of its own, not only the name of its page.
                let own = format!("{more} {}", self.words_of(&r));
                if has(&own) > 0 && fits(&format!("{name} {own}")) {
                    under.push(match &r.below {
                        Below::Grid(v) => Found::Key(n, r.title.clone(), v[0].1.into()),
                        _ => Found::Row(n, r.title.clone()),
                    });
                }
            }
            let rows = !under.is_empty();
            if let Some(g) = self.guides.iter().find(|g| Some(g.mode) == mode) {
                if g.lines.iter().any(|l| has(&format!("how it works {l}")) > 0 && fits(&format!("how it works {name} {l}"))) {
                    under.push(Found::Guide(n, g.mode));
                }
            }
            let by_name = fits(&format!("{name} {} {} {}", self.about_of(n), page_words(n, name), about.map_or("", |m| m.words)));
            let into = match () {
                _ if fits(name) => &mut called,
                _ if by_name => &mut named,
                _ if rows => &mut holding,
                _ if !under.is_empty() => &mut explained,
                _ => continue,
            };
            into.push(Found::Page(n));
            into.append(&mut under);
        }
        let mut v = called;
        v.append(&mut named);
        v.append(&mut holding);
        v.append(&mut explained);

        let tries: Vec<Found> = help::TRY.iter().filter(|(t, n)| fits(&format!("things to type try {t} {n}"))).map(|(t, _)| Found::Try(t)).collect();
        if !tries.is_empty() {
            v.push(Found::Part("Try in the launcher"));
            v.extend(tries);
        }
        v
    }

    /// Open what was found, and mark it where it stands. The search stays.
    pub fn open_found(&mut self, f: Found) {
        let (n, guide) = match &f {
            Found::Part(_) => return,
            Found::Try(t) => return self.follow(Act::Type(Mode::Home, (*t).into())),
            Found::Page(n) | Found::Row(n, _) | Found::Key(n, ..) => (*n, false),
            Found::Guide(n, _) => (*n, true),
        };
        self.settle();
        if n != self.at {
            self.go(n);
        }
        if self.guide != guide {
            self.show_guide(guide);
        }
        self.record = None;
        self.seek = matches!(f, Found::Row(..) | Found::Key(..));
        if !self.seek {
            self.scroll.to = 0.0;
        }
        self.chosen = Some(f);
        self.dirty = true;
    }

    /// To the result under the chosen one, or over it.
    pub(super) fn walk(&mut self, down: bool) {
        self.gather();
        // What types into the launcher is not opened in passing.
        let list: Vec<Found> = self.found().into_iter().filter(|f| !matches!(f, Found::Part(_) | Found::Try(_))).collect();
        if list.is_empty() {
            return;
        }
        let n = list.len();
        let i = match self.chosen.as_ref().and_then(|c| list.iter().position(|f| f == c)) {
            Some(i) => (i + if down { 1 } else { n - 1 }) % n,
            None => if down { 0 } else { n - 1 },
        };
        self.open_found(list[i].clone());
        view::show_found(self);
    }

    /// Done with searching: the pages are back on the left.
    pub fn end_search(&mut self) {
        if self.typing.as_deref() == Some(FIND) {
            self.typing = None;
        }
        self.find.set("");
        self.field_emptied();
        self.dirty = true;
    }

    /// Nothing is searched for any more.
    pub(super) fn field_emptied(&mut self) {
        self.chosen = None;
        self.seek = false;
        view::show_nav(self);
    }

    /// Every row of a page that can be found, each with more words for it.
    fn rows_of(&self, n: Nav) -> Vec<(String, Row)> {
        let all = |groups: Vec<Group>| {
            groups.into_iter().flat_map(|g| {
                let title = g.title;
                g.rows.into_iter().map(move |r| (title.clone(), r))
            })
        };
        match n {
            Nav::Prefs(i) => {
                let page = &self.pages[i];
                let mut v = Vec::new();
                if let Some(m) = page.mode.and_then(|m| m.about()) {
                    v.push((m.words.to_string(), self.tool_row(m)));
                }
                let files_ocr = self.on(crate::models::ON);
                v.extend(
                    page.prefs
                        .iter()
                        .filter(|p|!p.key.ends_with(".models"))
                        .filter(|p| files_ocr || !matches!(p.key, "files.ocr_when" | "files.ocr_kinds" | "files.video_ocr"))
                        .map(|p| {
                            let more = match p.kind {
                                Kind::Choice(c) => c.join(" "),
                                _ => String::new(),
                            };
                            (format!("{more} {}", setting_words(p.key)), self.row_of(p))
                        }),
                );
                if page.mode == Some(Mode::Files) && files_ocr {
                    v.extend(self.tool_model_rows(crate::models::CHOSEN).into_iter().map(|r| ("OCR".into(), r)));
                } else if page.mode == Some(Mode::Clipboard) && self.on("clipboard.ocr") {
                    v.extend(self.tool_model_rows(crate::models::CLIPBOARD_MODELS).into_iter().map(|r| ("OCR".into(), r)));
                }
                if let Some(f) = page.mode.and_then(tools::of) {
                    v.extend(all(f.settings(self)));
                }
                v
            }
            Nav::Setup => {
                // The keys are found among the shortcuts.
                let mut groups = self.setup();
                groups.retain(|g| g.title != "Keys");
                all(groups).collect()
            }
            Nav::Shortcuts => {
                let mut v: Vec<(String, Row)> = all(self.shortcuts()).filter(|r| !matches!(r.1.below, Below::Grid(_))).collect();
                // Those of the launcher one by one, with what each does.
                v.extend(help::KEYS.iter().chain(help::FIRST).map(|&(name, keys, what)| ("In the launcher".into(), Row::new(name, what, Control::None).below(Below::Grid(vec![(name, keys)])))));
                v
            }
            Nav::Installed => all(self.installed_groups()).collect(),
            Nav::Storage => all(self.storage_groups()).collect(),
            Nav::Models => all(self.models_page_for(engine::models::OCR)).collect(),
            Nav::SttModels => all(self.models_page_for(engine::models::STT)).collect(),
            Nav::TtsModels => all(self.models_page_for(engine::models::TTS)).collect(),
            Nav::Browse => all(self.browse_search_rows()).collect(),
            Nav::Extensions => all(self.extensions()).collect(),
            Nav::Data => all(self.data()).collect(),
            Nav::Update => all(self.update()).collect(),
            Nav::About => all(self.about()).collect(),
            Nav::Load => all(vec![self.memory_limits()]).collect(),
            // Settings that are found already.
            Nav::Changed => Vec::new(),
        }
    }

    /// All that a row can be found by.
    fn words_of(&self, r: &Row) -> String {
        let mut words = vec![r.title.clone(), r.note.clone(), r.warn.clone()];
        match &r.control {
            Control::Keys(k) | Control::Value(k) => words.push(k.clone()),
            Control::Key(_, Some(c)) => words.push(shortcuts::name(*c)),
            Control::Both(inside, any) => {
                words.extend(["shortcut hotkey".into(), inside.clone()]);
                match any {
                    Anywhere::Key(_, Some(c)) => words.push(shortcuts::name(*c)),
                    Anywhere::Line(l) => words.push(l.clone()),
                    _ => {}
                }
            }
            Control::Pick(p) => words.push(prefs::get(&self.set, p.key).into()),
            // What is kept, not what is being typed: the row must not leave.
            Control::Text(key, _) if prefs::pref(key).is_some() => words.push(prefs::get(&self.set, key).into()),
            _ => {}
        }
        match &r.below {
            Below::Many(_, v) | Below::Lines(v) => words.extend(v.iter().cloned()),
            Below::Grid(v) => words.extend(v.iter().map(|(_, keys)| (*keys).into())),
            _ => {}
        }
        words.extend(r.buttons.iter().map(|b| b.name.to_string()));
        let turn = match &r.control {
            Control::Turn(d, _) => Some(d),
            _ => None,
        };
        for d in turn.into_iter().chain(r.buttons.iter().map(|b| &b.act)) {
            let more = match d {
                Do::Show | Do::Quit | Do::Start => "launcher memory",
                Do::Stay => "daemon memory",
                Do::Login => "autostart startup boot",
                Do::Install => "setup reinstall",
                Do::Auto => "automatic auto-update background",
                Do::Default => "replace krunner super windows meta",
                Do::Ask(_, _, then) => match &**then {
                    Do::Remove | Do::RemoveAll => "uninstall delete",
                    Do::Unshelve(word) => {
                        // All of it, not only the line that shows.
                        words.extend(self.library.iter().filter(|k| k.word == *word).map(|k| k.text.clone()));
                        "library"
                    }
                    _ => "",
                },
                _ => "",
            };
            words.push(more.into());
        }
        words.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::Hit;
    use engine::library::Kept;
    use paint::text::Fonts;

    /// With something in the search field, and what it needs read.
    fn sought(a: &mut ControlApp, text: &str) {
        a.find.set(text);
        a.gather();
    }

    fn app() -> Option<ControlApp> {
        crate::desk::pretend();
        Some(ControlApp::new(Fonts::load(None)?, std::sync::Arc::new(|| {})))
    }

    /// The names of what is found under one page.
    fn under(a: &ControlApp, page: &str) -> Vec<String> {
        let mut in_page = false;
        let mut v = Vec::new();
        for f in a.found() {
            match f {
                Found::Page(n) => in_page = nav_face(a, n).0 == page,
                Found::Part(_) => in_page = false,
                Found::Row(_, t) | Found::Key(_, t, _) if in_page => v.push(t),
                Found::Guide(..) if in_page => v.push("How it works".into()),
                _ => {}
            }
        }
        v
    }

    fn lists(a: &ControlApp, page: &str) -> bool {
        a.found().iter().any(|f| matches!(f, Found::Page(n) if nav_face(a, *n).0 == page))
    }

    #[test]
    fn every_page_is_found_by_its_name() {
        let Some(mut a) = app() else { return };
        for n in a.nav.clone() {
            let name = nav_face(&a, n).0;
            sought(&mut a, name);
            assert!(lists(&a, name), "{name}");
        }
    }

    #[test]
    fn finds_what_is_not_a_setting() {
        let Some(mut a) = app() else { return };
        sought(&mut a, "alt+1");
        assert!(under(&a, "Shortcuts").iter().any(|t| t == "Pick by number"), "a key");
        sought(&mut a, "oklch");
        assert_eq!(under(&a, "Colours"), ["How it works"], "a guide");
        sought(&mut a, "uninstall");
        a.facts.installed = true;
        assert_eq!(under(&a, "Zeph"), ["Remove Zeph", "Remove everything"], "another word for it");
        sought(&mut a, "zebra");
        a.library = vec![Kept { word: "sig".into(), text: format!("{} zebra", "and so on ".repeat(20)) }];
        assert_eq!(under(&a, "Library"), ["sig"], "past the line that shows");
    }

    #[test]
    fn where_the_parts_stand_is_found() {
        let Some(mut a) = app() else { return };
        for word in ["left", "right", "side", "column", "move", "position", "layout", "actions", "suggestions", "move actions to left", "mirrored"] {
            sought(&mut a, word);
            assert!(under(&a, "First page").iter().any(|t| t == "Layout"), "{word}: {:?}", a.found());
        }
    }

    #[test]
    fn says_why_there_is_no_sleep() {
        let Some(mut a) = app() else { return };
        a.session.able = Some(Vec::new());
        sought(&mut a, "sleep");
        assert!(under(&a, "First page").iter().any(|t| t == "Which buttons"));
    }

    #[test]
    fn either_spelling_finds_it() {
        let Some(mut a) = app() else { return };
        sought(&mut a, "accent color");
        assert!(under(&a, "Style and colours").iter().any(|t| t == "Accent colour"));
    }

    #[test]
    fn a_page_called_so_comes_first() {
        let Some(mut a) = app() else { return };
        // "Appearance" has it too, and its pages stand higher on the left.
        sought(&mut a, "app");
        assert!(matches!(a.found().first(), Some(Found::Page(n)) if nav_face(&a, *n).0 == "Apps"));
    }

    /// Opening a result, and pressing elsewhere, leaves the search as it was.
    #[test]
    fn a_search_stays_until_it_is_ended() {
        let Some(mut a) = app() else { return };
        a.edit(FIND);
        a.field.insert("accent");
        a.walk(true);
        let chosen = a.chosen.clone().expect("a first result");
        a.walk(true);
        assert_ne!(a.chosen.as_ref(), Some(&chosen), "on to the next");
        a.walk(false);
        assert_eq!(a.chosen, Some(chosen), "and back");
        a.edit(FIND);
        a.press(Hit::Solid, a.panel);
        assert_eq!((a.sought().as_str(), a.typing.as_deref()), ("accent", None), "a press on nothing");
        a.end_search();
        assert_eq!((a.sought().as_str(), &a.chosen), ("", &None));
    }

    #[test]
    fn nothing_is_read_for_a_search_that_is_over() {
        let Some(mut a) = app() else { return };
        sought(&mut a, "files");
        assert!(!a.guides.is_empty());
        sought(&mut a, "");
        assert!(a.guides.is_empty());
    }
}
