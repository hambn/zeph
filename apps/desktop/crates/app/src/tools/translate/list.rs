use crate::item::{Mode, Row, What};
use crate::launcher::App;
use crate::launcher::rows::of;
use crate::prefs;
use crate::tools::translate;
use engine::net::{self, language_name};
use engine::time;

/// "hello to german", "translate good morning into Persian"
/// `codes`: "to fa" too, unless the code is also an English word.
pub fn asked_language(text: &str, codes: bool) -> Option<(&str, &'static str)> {
    let t = text.get(..10).filter(|p| p.eq_ignore_ascii_case("translate ")).map_or(text, |_| text[10..].trim());
    let (at, len) = [" to ", " in ", " into "].iter().filter_map(|w| t.rfind(w).map(|i| (i, w.len()))).max()?;
    let (words, to) = (t[..at].trim(), t[at + len..].trim());
    let l = net::language(to).filter(|l| l.0.eq_ignore_ascii_case(to) || to.eq_ignore_ascii_case("farsi") || (codes && to == to.to_lowercase() && !["is", "it", "he", "hi", "no", "la", "id", "uk"].contains(&to)))?;
    (words.contains(char::is_alphabetic)).then_some((words, l.1))
}

/// Every language, the ones used before first.
pub fn by_use(a: &App) -> Vec<(&'static str, &'static str)> {
    let now = time::now();
    let off = prefs::list(&a.world.set, "translate.off");
    let mut v: Vec<(f32, (&str, &str))> = net::LANGUAGES.iter().filter(|l| !off.contains(&l.0)).map(|l| (a.world.usage.count(&format!("to:{}", l.1), now), *l)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().map(|l| l.1).collect()
}

pub fn chosen_source(a: &App) -> Option<&'static str> {
    a.tools.translate.from.filter(|_| a.mode == Mode::Translate)
}

pub fn from_to(a: &App, from: Option<&'static str>, to: &str, text: &str) -> String {
    let real = translate::source(from, text);
    let found = a.tools.translate.translation(text, real, to).and_then(|t| t.from);
    match language_name(found.unwrap_or(real)) {
        "" => format!("To {}", language_name(to)),
        l => format!("{l} to {}", language_name(to)),
    }
}

pub fn translation(a: &App, from: Option<&'static str>, to: &'static str, text: &str) -> Row {
    let done = a.tools.translate.translation(text, translate::source(from, text), to).map(|t| t.text.clone());
    let what = What::Translate(from, to, text.into());
    if a.mode == Mode::Home {
        return of(Mode::Translate, done.unwrap_or_else(|| format!("Translate “{text}”")), from_to(a, from, to, text), what);
    }
    let mut r = of(Mode::Translate, language_name(to), done.unwrap_or_default(), what);
    r.id = format!("to:{to}");
    r.side = to.split('-').next().unwrap_or("").to_uppercase();
    r
}

pub fn languages(a: &App, q: &str) -> Vec<Row> {
    let (from, text) = (chosen_source(a), asked_language(q, true));
    // "how do you say this in English" is itself what to translate.
    if let Some((words, to)) = text.filter(|(words, to)| translate::source(from, words) != *to) {
        return vec![translation(a, from, to, words)];
    }
    let real = translate::source(from, q);
    let mut v: Vec<_> = a.tools.translate.languages.iter().copied().filter(|l| l.1 != real).collect();
    // A text nobody knows yet is English more often than not, so that is not
    // the first to translate it to.
    if real.is_empty() && v.len() > 1 && v[0].1 == "en" {
        v.swap(0, 1);
    }
    v.into_iter().map(|l| translation(a, from, l.1, q)).collect()
}

/// “hello to german”, typed on the first page.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if a.world.has(Mode::Translate) {
        out.extend(asked_language(text, false).filter(|(t, to)| translate::source(None, t) != *to).map(|(t, to)| translation(a, None, to, t)));
    }
}

#[cfg(test)]
mod tests {
    use super::asked_language;
    #[test]
    fn finds_the_language_asked_for() {
        for (t, l) in [("hi to turkish", ("hi", "tr")), ("translate thank you into Japanese", ("thank you", "ja")), ("good night to fa", ("good night", "fa")), ("hello to Farsi", ("hello", "fa"))] {
            assert_eq!(asked_language(t, true), Some(l), "{t}");
        }
        for t in ["I work in IT", "we live in uk", "come to LA", "to german", "12 to german"] {
            assert_eq!(asked_language(t, true), None, "{t}");
        }
        assert_eq!(asked_language("good night to fa", false), None);
    }
}
