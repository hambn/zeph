use super::acts::TranslateAct;
use crate::features::translate;
use crate::features::translate::list::from_to;
use crate::item::{Act, Details, action};
use crate::launcher::App;
use crate::prefs;
use crate::ui::glyphs::Glyph;
use host::Clip;

/// A text and its translation.
pub fn details(a: &App, from: Option<&'static str>, to: &'static str, text: &str, d: &mut Details) {
    let fact = |d: &mut Details, k: &str, v: String| d.facts.push((k.into(), v));
    let done = a.features.translate.translation(text, translate::source(from, text), to);
    d.about = from_to(a, from, to, text);
    if let Some(t) = done.filter(|_| !text.is_empty()) {
        d.facts = t.others.iter().filter(|o| o.1 != t.text).take(5).enumerate().map(|(i, o)| (if i == 0 { "Also".into() } else { o.0.clone() }, o.1.clone())).collect();
        d.acts.push(action(Glyph::Copy, "Copy translation", "Enter", Act::Copy(Clip::Text(t.text.clone()))));
        return;
    }
    if text.is_empty() {
        d.about = "Type what to translate, then choose the language.".into();
        return;
    }
    fact(d, "Sent to", format!("{}, only when you ask", prefs::get(&a.set, "translate.service")));
    d.acts.push(action(Glyph::Translate, "Translate", "Enter", Act::Translate(TranslateAct::Ask(from, to, text.to_string()))));
}
