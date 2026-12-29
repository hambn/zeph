//! The words that were looked up.

use crate::item::Mode;
use crate::launcher::App;
use crate::prefs;
use crate::work::{Done, Lane};
use engine::dict::{self, Word};
use engine::time;

#[derive(Default)]
pub struct State {
    /// Words looked up, the last one first.
    pub words: Vec<Word>,
}

impl State {
    pub fn word(&self, w: &str) -> Option<&Word> {
        self.words.iter().find(|x| x.word.eq_ignore_ascii_case(w))
    }

    fn keep_word(&mut self, w: Word) {
        self.words.retain(|x| !x.word.eq_ignore_ascii_case(&w.word));
        self.words.insert(0, w);
        self.words.truncate(12);
    }
}

impl App {
    /// Ask about a word. Only for a key or a click that asked for it.
    pub fn look_up(&mut self, text: String) {
        self.show_text(Mode::Dictionary, &text);
        self.waits = Some(format!("Looking up “{text}”…"));
        self.world.usage.add(&format!("word:{}", text.to_lowercase()), time::now(), 0);
        self.world.usage.save();
        let source = self.dictionary();
        self.kit.work.run(Lane::Slow, move || {
            let r = dict::look(&text, source);
            Some(Box::new(move |a: &mut App| {
                let r = match r {
                    Ok(w) => {
                        // Found under another way of writing it.
                        if w.word != text && a.mode == Mode::Dictionary && a.field.text.trim() == text {
                            a.field.set(&w.word);
                        }
                        a.tools.dictionary.keep_word(w);
                        Ok(())
                    }
                    Err((e, like)) => {
                        a.world.usage.forget(&format!("word:{}", text.to_lowercase()));
                        a.tools.dictionary.keep_word(Word { word: text, near: like, ..Word::default() });
                        Err(e)
                    }
                };
                a.arrived(r)
            }) as Done)
        });
    }

    fn dictionary(&self) -> dict::Source {
        match prefs::get(&self.world.set, "dictionary.source") {
            "Wiktionary" => dict::Source::Wiktionary,
            "Free Dictionary" => dict::Source::Free,
            _ => dict::Source::Both,
        }
    }

    /// A word that was looked up before is at hand without asking anyone.
    pub fn recall(&mut self, word: &str) {
        if word.is_empty() || self.world.usage.last(&format!("word:{}", word.to_lowercase())) == 0 || self.tools.dictionary.word(word).is_some() {
            return;
        }
        if let Some(w) = dict::known(word, self.dictionary()) {
            self.tools.dictionary.keep_word(w);
        }
    }
}
