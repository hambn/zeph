//! What was translated, and between which languages.

use crate::item::Mode;
use crate::launcher::App;
use crate::prefs;
use crate::ui::field::MOST;
use crate::work::{Done, Lane};
use engine::net::{self, Translation};
use engine::time;

const ALREADY: &str = "It is in that language already. Choose another language to translate from or to.";

pub struct Translated {
    pub text: String,
    pub from: &'static str,
    pub to: &'static str,
    pub result: Translation,
}

#[derive(Default)]
pub struct State {
    pub translated: Vec<Translated>,
    /// Languages, the ones used most first. Settled while the mode is open.
    pub languages: Vec<(&'static str, &'static str)>,
    /// The language chosen to translate from, or none to detect it.
    pub from: Option<&'static str>,
    /// How far each side of a translation is scrolled.
    pub read: [f32; 2],
}

impl State {
    pub fn translation(&self, text: &str, from: &str, to: &str) -> Option<&Translation> {
        self.translated.iter().find(|t| t.text == text && t.from == from && t.to == to).map(|t| &t.result)
    }

    pub fn keep(&mut self, t: Translated) {
        self.translated.insert(0, t);
        self.translated.truncate(20);
    }
}

/// The language a text would be translated from. Empty when the service is
/// to find out.
pub fn source(chosen: Option<&'static str>, text: &str) -> &'static str {
    chosen.or_else(|| net::guess(text)).unwrap_or("")
}

impl App {
    pub fn translate(&mut self, from: Option<&'static str>, to: &'static str, text: String) {
        if self.mode != Mode::Translate {
            self.show_text(Mode::Translate, &text);
        }
        let real = source(from, &text);
        if real == to {
            self.tell(ALREADY);
            return;
        }
        let id = format!("to:{to}");
        self.world.usage.add(&id, time::now(), 0);
        self.world.usage.save();
        if let Some(i) = self.list.rows.iter().position(|r| r.id == id) {
            self.select(i);
        }
        self.waits = Some("Translating…".into());
        let server = (prefs::get(&self.world.set, "translate.service") == "LibreTranslate").then(|| prefs::get(&self.world.set, "translate.server").to_string());
        self.kit.work.run(Lane::Slow, move || {
            let r = net::translate(&text, real, to, server.as_deref());
            Some(Box::new(move |a: &mut App| {
                let r = r.and_then(|result| {
                    if result.from == Some(to) && result.text.to_lowercase() == text.to_lowercase() {
                        return Err(ALREADY.into());
                    }
                    if text.chars().count() + 10 > MOST {
                        a.tell("Only the first 4,000 characters were translated");
                    }
                    a.tools.translate.keep(Translated { text, from: real, to, result });
                    Ok(())
                });
                a.arrived(r)
            }) as Done)
        });
    }
}
