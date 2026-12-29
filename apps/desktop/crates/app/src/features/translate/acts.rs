//! What a key or a click does.

use crate::features::translate::{self, Translated, card};
use crate::features::translate::list::by_use;
use crate::item::Mode;
use crate::launcher::App;
use crate::launcher::hero::Hero;
use engine::net::language_name;
use host::Clip;

/// What only translating does. A language is its code.
#[derive(Clone, Debug)]
pub enum TranslateAct {
    /// Let the language be chosen that a text is in, or is to be in.
    PickFrom,
    PickTo,
    /// The language chosen; none is to find it out.
    From(Option<&'static str>),
    To(&'static str),
    Swap,
    /// Have a text translated, from and to these.
    Ask(Option<&'static str>, &'static str, String),
}

pub fn run(a: &mut App, act: TranslateAct) {
    match act {
        TranslateAct::PickFrom => choose(a, false),
        TranslateAct::PickTo => choose(a, true),
        TranslateAct::From(l) => from(a, l),
        TranslateAct::To(l) => to(a, l),
        TranslateAct::Swap => swap(a),
        TranslateAct::Ask(from, to, text) => a.translate(from, to, text),
    }
}

/// The languages for one side of the card.
fn choose(a: &mut App, to: bool) {
    if a.features.translate.languages.is_empty() {
        a.features.translate.languages = by_use(a);
    }
    a.popup(card::languages(a, to));
}

/// The language it is in.
fn from(a: &mut App, l: Option<&'static str>) {
    words(a);
    a.features.translate.from = l;
    a.rebuild(true);
}

/// The language it is wanted in.
fn to(a: &mut App, l: &'static str) {
    // Choosing it is asking for it.
    let text = words(a);
    let from = a.features.translate.from;
    if text.is_empty() || a.features.translate.translation(&text, translate::source(from, &text), l).is_some() {
        used(a, l);
        a.rebuild(false);
        show(a, l);
    } else {
        a.translate(from, l, text);
    }
}

/// The two sides of the card, the other way round.
fn swap(a: &mut App) {
    let Some(Hero::Words(_, to, _)) = a.hero.clone() else { return };
    let text = words(a);
    let real = translate::source(a.features.translate.from, &text);
    let done = a.features.translate.translation(&text, real, to).cloned();
    let real = Some(real).filter(|l| !l.is_empty()).or(done.as_ref().and_then(|t| t.from)).unwrap_or("en");
    if real == to {
        return;
    }
    used(a, real);
    a.features.translate.from = Some(to);
    if let Some(t) = done {
        let result = engine::net::Translation { text, ..Default::default() };
        a.features.translate.keep(Translated { text: t.text.clone(), from: to, to: real, result });
        a.field.set(&t.text);
    }
    a.changed();
    show(a, real);
}

/// Count a language as used, and have it in the list even if it is not among
/// those offered.
fn used(a: &mut App, l: &'static str) {
    a.usage.add(&format!("to:{l}"), engine::time::now(), 0);
    let mut v = by_use(a);
    if !v.iter().any(|x| x.1 == l) {
        v.insert(0, (language_name(l), l));
    }
    a.features.translate.languages = v;
}

/// Choose a language in the list. The one used most is first, which need not
/// be the one just asked for.
fn show(a: &mut App, l: &str) {
    if let Some(i) = a.rows.iter().position(|r| r.id == format!("to:{l}")) {
        a.select(i);
    }
}

/// Paste a text with its lines.
pub fn paste(a: &mut App) -> bool {
    let Some(Clip::Text(t)) = a.clip.clone() else { return false };
    a.field.insert_lines(t.trim());
    a.changed();
    true
}

/// The text in the card, in the mode for it.
fn words(a: &mut App) -> String {
    let Some(Hero::Words(_, _, t)) = a.hero.clone() else { return String::new() };
    if a.mode != Mode::Translate || a.field.text.trim() != t {
        a.show_text(Mode::Translate, &t);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::net::Translation;

    fn app(text: &str) -> Option<App> {
        crate::desk::pretend();
        let mut a = App::new(paint::text::Fonts::load(None)?, std::sync::Arc::new(|| {}));
        a.usage = Default::default();
        // Others are used more than the two at hand.
        for _ in 0..9 {
            a.usage.add("to:es", engine::time::now(), 0);
        }
        a.show_text(Mode::Translate, text);
        Some(a)
    }

    fn came(a: &mut App, from: &'static str, to: &'static str, text: &str, t: &str, found: Option<&'static str>) {
        let result = Translation { text: t.into(), others: Vec::new(), from: found };
        a.features.translate.keep(Translated { text: text.into(), from, to, result });
        a.rebuild(true);
        show(a, to);
    }

    fn sides(a: &App) -> (Option<&'static str>, &'static str, String) {
        let Some(Hero::Words(f, t, s)) = a.hero.clone() else { panic!("no card") };
        (f, t, s)
    }

    #[test]
    fn turns_around() {
        let Some(mut a) = app("good morning") else { return };
        came(&mut a, "en", "tr", "good morning", "günaydın", None);
        assert_eq!(sides(&a).1, "tr");
        swap(&mut a);
        // Back to English, not to the language used most.
        assert_eq!(sides(&a), (Some("tr"), "en", "günaydın".into()));
        assert_eq!(a.features.translate.translation("günaydın", "tr", "en").map(|t| t.text.as_str()), Some("good morning"));
        swap(&mut a);
        assert_eq!(sides(&a), (Some("en"), "tr", "good morning".into()));
    }

    #[test]
    fn leaves_what_is_not_known_to_the_service() {
        let Some(mut a) = app("kedi") else { return };
        assert_eq!(translate::source(None, "kedi"), "");
        came(&mut a, "", "fr", "kedi", "chat", Some("tr"));
        swap(&mut a);
        assert_eq!(sides(&a), (Some("fr"), "tr", "chat".into()));
    }

    #[test]
    fn keeps_the_lines_of_a_text() {
        let Some(mut a) = app("") else { return };
        a.clip = Some(Clip::Text("Good morning.\r\nHow are you?\n".into()));
        assert!(paste(&mut a));
        assert_eq!(sides(&a).2, "Good morning.\nHow are you?");
        // A sentence about a language is not a wish for it.
        a.show_text(Mode::Translate, "how do you say this in English");
        assert_eq!(sides(&a).2, "how do you say this in English");
        assert!(a.rows.len() > 1);
    }
}
