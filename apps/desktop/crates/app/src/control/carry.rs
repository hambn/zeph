//! Where the window is, in words, for the newer version that goes on with it.
//! Either version may know more of them than the other.

use super::{ControlApp, Nav, News};
use crate::update::VERSION;

/// Between the parts of a line, and between lines. Nobody types these.
const PART: char = '\x1f';
const LINE: char = '\x1e';

impl ControlApp {
    /// Whether nothing is half done that would be lost.
    pub fn settled(&self) -> bool {
        let still = !self.scroll.moving() && !self.side.moving() && !self.reader.scroll.moving();
        still && self.busy.is_none() && self.typing.is_none() && self.menu.is_none() && self.shade.is_none() && self.record.is_none() && self.pressed.is_none() && self.drag.is_none()
    }

    /// Say where it is.
    pub fn left(&self) -> String {
        let mut lines = vec![vec!["version".to_string(), VERSION.into()]];
        let mut say = |name: &str, parts: &[&str]| lines.push([name].iter().chain(parts).map(|s| s.to_string()).collect());
        for (name, pages) in [("behind", &self.behind), ("ahead", &self.ahead)] {
            pages.iter().for_each(|p| say(name, &[&self.word_of(*p)]));
        }
        say("at", &[&self.word_of((self.at, self.guide))]);
        say("scroll", &[&self.scroll.at.to_string(), &self.side.at.to_string(), &self.reader.scroll.at.to_string()]);
        say("size", &[&self.floating.0.to_string(), &self.floating.1.to_string()]);
        say("find", &[&self.find.text]);
        self.drafts.iter().for_each(|(id, t)| say("draft", &[id, t]));
        for (name, done) in [("news", matches!(self.news, News::Done)), ("built", matches!(self.built, News::Done))] {
            if done {
                say(name, &[]);
            }
        }
        lines.into_iter().map(|l| l.join(&PART.to_string())).collect::<Vec<_>>().join(&LINE.to_string())
    }

    /// Be where the version before was.
    pub fn take_up(&mut self, state: &str) {
        let lines: Vec<Vec<&str>> = state.split(LINE).map(|l| l.split(PART).collect()).collect();
        let of = |name: &'static str| lines.iter().filter(move |l| l[0] == name).map(|l| &l[1..]);
        let number = |t: Option<&&str>| t.and_then(|t| t.parse::<f32>().ok()).filter(|n| n.is_finite()).unwrap_or(0.0);
        if let Some([word]) = of("at").next() {
            self.go_named(word);
        }
        let pages = |a: &ControlApp, name| of(name).filter_map(|p| a.named(p.first()?)).collect();
        self.behind = pages(self, "behind");
        self.ahead = pages(self, "ahead");
        if let Some(p) = of("scroll").next() {
            self.scroll.jump(number(p.first()));
            self.side.jump(number(p.get(1)));
            self.reader.scroll.jump(number(p.get(2)));
        }
        if let Some(p) = of("size").next().filter(|p| number(p.first()) > 0.0 && number(p.get(1)) > 0.0) {
            self.floating = (number(p.first()) as u32, number(p.get(1)) as u32);
        }
        if let Some([t]) = of("find").next().filter(|p| p.iter().any(|t| !t.is_empty())) {
            self.find.set(t);
            self.gather();
        }
        for p in of("draft") {
            if let [id, t] = p {
                self.drafts.insert(id.to_string(), t.to_string());
            }
        }
        if of("news").next().is_some() {
            self.news = News::Same;
        }
        if of("built").next().is_some() {
            self.built = News::Same;
        }
        if of("version").next().is_some_and(|p| p != [VERSION]) {
            self.tell(format!("This is Zeph {VERSION} now"));
        }
    }

    /// The word that `named` knows a page by.
    fn word_of(&self, (n, guide): (Nav, bool)) -> String {
        let word = match n {
            Nav::Prefs(i) => &self.pages[i].name,
            Nav::Installed => "installed-models",
            Nav::Storage => "model-storage",
            Nav::Models => "ocr-models",
            Nav::SttModels => "stt-models",
            Nav::TtsModels => "tts-models",
            Nav::Browse => "marketplace",
            Nav::Extensions => "extensions",
            Nav::Setup => "setup",
            Nav::Shortcuts => "shortcuts",
            Nav::Load => "resources",
            Nav::Changed => "changed",
            Nav::Data => "data",
            Nav::Update => "update",
            Nav::About => "about",
        };
        format!("{word}{}", if guide { " how" } else { "" })
    }
}
