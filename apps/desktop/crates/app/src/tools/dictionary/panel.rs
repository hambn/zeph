use crate::item::{Act, Art, Details, Mode, action};
use crate::launcher::App;
use crate::ui::doc::Block;
use crate::ui::glyphs::Glyph;
use engine::web;
use host::Clip;
use std::rc::Rc;

/// A word that has not been looked up yet.
pub fn ask(text: &str, d: &mut Details) {
    d.title = text.to_string();
    d.about = "Meanings, sound, origin and examples".into();
    d.acts.push(action(Glyph::Book, "Look up", "Enter", Act::Fetch(Mode::Dictionary, text.to_string())));
    d.acts.push(action(Glyph::Open, "Open on Wiktionary", "Ctrl+Enter", Act::Url(wiktionary(text))));
}

/// A word from the dictionary, laid out like a page of one.
pub fn details(a: &App, w: &str, d: &mut Details) {
    let Some(x) = a.tools.dictionary.word(w) else { return };
    let mut v = Vec::new();
    let sound = if !x.audio.is_empty() { Some(Act::Play(x.audio.clone(), x.word.clone())) } else { a.world.speaks.then(|| Act::Speak("en", x.word.clone())) };
    v.push(Block::Title(if x.syllables.is_empty() { x.word.clone() } else { x.syllables.clone() }, sound.clone().map(|s| (Glyph::Volume, s))));
    if !x.sounds.is_empty() {
        v.push(Block::Note(x.sounds.iter().take(3).map(|(p, s)| if p.is_empty() { s.clone() } else { format!("{p} {s}") }).collect::<Vec<_>>().join("   ")));
    }
    for e in &x.entries {
        v.push(Block::Head(e.part.clone()));
        if !e.forms.is_empty() {
            v.push(Block::Note(e.forms.clone()));
        }
        v.extend(e.senses.iter().enumerate().map(|(i, s)| Block::Sense(i + 1, s.meaning.clone(), s.examples.clone())));
    }
    for (head, list) in [("Similar", &x.same), ("Opposite", &x.opposite)] {
        if !list.is_empty() {
            v.push(Block::Head(head.into()));
            v.push(Block::Chips(list.iter().take(12).map(|w| (Glyph::Book, w.clone(), Act::Fetch(Mode::Dictionary, w.clone()))).collect()));
        }
    }
    if !x.origins.is_empty() {
        v.push(Block::Head("Origin".into()));
        v.extend(x.origins.iter().map(|o| Block::Text(o.clone())));
    }
    v.extend(x.notes.iter().map(|n| Block::Note(n.clone())));
    let first = x.entries.iter().find_map(|e| e.senses.first()).map_or(String::new(), |s| s.meaning.clone());
    d.title = x.word.clone();
    d.art = Art::Doc(Rc::new(v));
    d.acts.push(action(Glyph::Copy, "Copy meaning", "Enter", Act::Copy(Clip::Text(first))));
    if let Some(s) = sound {
        d.acts.push(action(Glyph::Volume, "Say it", "Ctrl+Enter", s));
    }
    d.acts.push(action(Glyph::Text, "Copy the word", "Ctrl+C", Act::Copy(Clip::Text(x.word.clone()))));
    d.acts.push(action(Glyph::Open, "Open on Wiktionary", "", Act::Url(wiktionary(&x.word))));
}

fn wiktionary(w: &str) -> String {
    format!("https://en.wiktionary.org/wiki/{}", web::encode_path(w))
}
