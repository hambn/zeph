use crate::item::{Act, Art, Details, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use host::Clip;

/// A kept word.
pub fn details(a: &App, word: &str, words: &str, d: &mut Details) {
    let Some(k) = a.kept(word).cloned() else { return };
    let copied = if let Some(Clip::Text(t)) = &a.world.clip { t.clone() } else { String::new() };
    let t = k.filled(words, &copied);
    d.title = k.word.clone();
    if k.link() {
        d.about = t.clone();
        d.acts.push(action(Glyph::Open, "Open in browser", "Enter", Act::Url(t.clone())));
        if k.asks() && words.is_empty() {
            d.facts.push(("With words".into(), format!("{} …", k.word)));
        }
        d.acts.push(action(Glyph::Copy, "Copy link", "Ctrl+C", Act::Copy(Clip::Text(t))));
    } else {
        d.art = Art::Text(t.clone(), false);
        d.acts.push(action(Glyph::Copy, "Copy", "Enter", Act::Copy(Clip::Text(t))));
    }
    let ask = format!("Drop “{}” from your library?", k.word);
    d.acts.push(action(Glyph::Trash, "Drop it", "Ctrl+Delete", Act::Confirm { ask, yes: "Drop", act: Box::new(Act::Shelve(k.word.clone(), None)) }));
}
