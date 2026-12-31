//! Going from page to page.

use super::ControlApp;
use super::act::{execute, open};
use super::parts::Nav;
use crate::control::view;
use crate::desk;
use crate::item::{self, Act, Mode};
use crate::here::setup;
use crate::run;
use engine::library;

impl ControlApp {
    /// To the page a word names: a tool, or one of the others.
    pub fn go_named(&mut self, word: &str) {
        if let Some((n, guide)) = self.named(word) {
            self.go(n);
            self.guide = guide && self.tool().is_some();
        }
    }

    /// That page, and whether its guide is meant.
    pub(super) fn named(&self, word: &str) -> Option<(Nav, bool)> {
        let word = word.trim().to_lowercase();
        let (word, guide) = word.strip_suffix(" how").map_or((word.as_str(), false), |w| (w, true));
        let mode = item::named(word);
        let page = self.pages.iter().position(|p| p.name.to_lowercase() == word || (mode.is_some() && p.mode == mode));
        let nav = match word {
            "models" | "installed-models" | "ml" | "ai" => Some(Nav::Installed),
            "model-storage" => Some(Nav::Storage),
            "ocr models" | "ocr-models" => Some(Nav::Models),
            "stt models" | "stt-models" | "speech models" | "tinyasr" => Some(Nav::SttModels),
            "tts" | "tts models" | "tts-models" | "voice models" => Some(if crate::models::piper_available(){Nav::TtsModels}else{Nav::Installed}),
            "discover" | "browse" | "marketplace" | "store" | "browse models" | "browse-models" => Some(Nav::Browse),
            "extensions" => Some(Nav::Extensions),
            "" | "setup" | "zeph" => Some(Nav::Setup),
            "shortcuts" | "keys" => Some(Nav::Shortcuts),
            "resources" | "load" => Some(Nav::Load),
            "changed" | "reset" => Some(Nav::Changed),
            "look" | "appearance" | "style" => Some(Nav::Prefs(1)),
            "data" => Some(Nav::Data),
            "update" | "updates" => Some(Nav::Update),
            "about" => Some(Nav::About),
            _ => page.map(Nav::Prefs),
        };
        nav.map(|n| (n, guide))
    }

    /// Do what an example, or a link, in it says.
    pub(super) fn follow(&mut self, act: Act) {
        match act {
            Act::Type(m, t) => {
                let id = if m == Mode::Graph { "graph".into() } else { m.about().map_or("home".into(), |a| a.id()) };
                if desk::pretending() {
                    self.tell("Only a picture");
                } else if !run::tell(&format!("show {id} {t}")) {
                    execute(&[&setup::program().to_string_lossy(), "show", &id, &t]);
                }
            }
            Act::Learn(m) => {
                if let Some(i) = self.pages.iter().position(|p| p.mode == Some(m)) {
                    self.go(Nav::Prefs(i));
                    self.guide = true;
                }
            }
            Act::Settings(p) => self.go_named(&p),
            Act::Url(u) => open(&u),
            _ => {}
        }
    }

    pub fn go(&mut self, n: Nav) {
        if n != self.at {
            self.behind.push((self.at, self.guide));
            if self.behind.len() > 50 {
                self.behind.remove(0);
            }
            self.ahead.clear();
        }
        self.arrive(n);
    }

    /// To the page before, or with `forward` to the one that was left that way.
    pub(super) fn travel(&mut self, forward: bool) {
        let (from, to) = if forward { (&mut self.ahead, &mut self.behind) } else { (&mut self.behind, &mut self.ahead) };
        let Some((n, guide)) = from.pop() else { return };
        to.push((self.at, self.guide));
        self.settle();
        self.menu = None;
        self.arrive(n);
        self.guide = guide && self.tool().is_some();
        view::show_nav(self);
    }

    fn arrive(&mut self, n: Nav) {
        self.settle();
        // Going through the tools with the arrows stays with what is read.
        self.guide &= matches!(n, Nav::Prefs(i) if self.pages[i].mode.is_some());
        self.doc = None;
        self.at = n;
        self.scroll.jump(0.0);
        self.focus = None;
        self.chosen = None;
        self.seek = false;
        match n {
            Nav::Installed | Nav::Storage | Nav::Models | Nav::SttModels | Nav::TtsModels | Nav::Browse => {
                self.look_at_models();
                if n != Nav::Browse {
                    self.browse_detail = None;
                }
            }
            Nav::Extensions => self.look_up(),
            Nav::Setup | Nav::Data | Nav::Update | Nav::Shortcuts | Nav::Changed | Nav::Load | Nav::About => self.check_facts(),
            Nav::Prefs(i) => {
                if self.pages[i].mode==Some(Mode::Library) {self.library=library::load();}
                if matches!(self.pages[i].mode,Some(Mode::Files|Mode::Clipboard|Mode::Stt|Mode::Ocr)){self.look_at_models();}
            }
        }
        self.record = None;
        self.check_keys();
        self.dirty = true;
    }

    /// What a page is for, in a line.
    pub fn about_of(&self, n: Nav) -> &'static str {
        match n {
            Nav::Prefs(i) => self.pages[i].about,
            Nav::Installed => "Local models and the tools that use them",
            Nav::Storage => "Manage model folders and updates",
            Nav::Models => "Manage downloaded and recommended OCR models, or turn OCR off everywhere",
            Nav::SttModels => "Manage Telegram TinyASR live speech recognition models, or turn STT off everywhere",
            Nav::TtsModels => "Manage local Piper neural Text-to-Speech voices, or turn TTS off everywhere",
            Nav::Browse => "Filter the catalog or search online for more models",
            Nav::Extensions => "Keywords of your own, answered by small programs",
            Nav::Setup => "Install it, open it with any key, make it your launcher",
            Nav::Shortcuts => "Every key in one place; they can be changed here and on their own pages",
            Nav::Load => "What Zeph, its tools and the other launchers take",
            Nav::Changed => "What is not as it came, and the way back",
            Nav::Data => "What it keeps on this computer, and what it can forget",
            Nav::Update => "Newer versions, and how they come",
            Nav::About => "This version, where it comes from and what it sends",
        }
    }
}
