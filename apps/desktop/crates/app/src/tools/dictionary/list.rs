use crate::item::{Mode, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, examples, of};
use crate::prefs;

pub fn book(w: &str, note: impl Into<String>) -> Row {
    let mut r = of(Mode::Dictionary, w, note, What::Ask(Mode::Dictionary, w.into()));
    r.id = format!("word:{}", w.to_lowercase());
    r
}

/// The word itself with what it means first, ready to be read beside the list.
pub fn meanings(a: &App, w: &str) -> List {
    let known = a.tools.dictionary.word(w);
    if let Some(x) = known.filter(|x| !x.entries.is_empty()) {
        let first = x.entries.iter().find_map(|e| e.senses.first()).map_or("", |s| &s.meaning);
        let mut r = book(&x.word, first);
        r.what = What::Word(x.word.clone());
        r.side = x.entries[0].part.clone();
        let mut rows = vec![r];
        let mut heads = Vec::new();
        if a.mode == Mode::Dictionary {
            let near: Vec<Row> = x.near.iter().filter(|n| !n.eq_ignore_ascii_case(&x.word)).map(|n| book(n, "")).collect();
            if !near.is_empty() {
                heads.push((1, "Begins the same".into()));
                rows.extend(near);
            }
        }
        return (rows, heads);
    }
    let from = prefs::get(&a.world.set, "dictionary.source");
    let from = if from == "Both" { "Wiktionary and Free Dictionary" } else { from };
    let mut r = book(w, format!("From {from}, when you press Enter"));
    r.title = format!("Look up “{w}”");
    let mut rows = vec![r];
    let mut heads = Vec::new();
    if let Some(x) = known.filter(|x| a.mode == Mode::Dictionary && !x.near.is_empty()) {
        rows[0].note = "Nothing was found. Enter asks again".into();
        heads.push((1, "Did you mean".into()));
        rows.extend(x.near.iter().map(|n| book(n, "")));
    }
    (rows, heads)
}

pub fn dictionary(a: &App, q: &str) -> List {
    if !q.is_empty() {
        return meanings(a, q);
    }
    let mut words: Vec<(u64, &str)> = a.world.usage.keys("word:").map(|w| (a.world.usage.last(&format!("word:{w}")), w)).collect();
    words.sort_by(|a, b| b.0.cmp(&a.0));
    if words.is_empty() {
        return (examples(Mode::Dictionary, &[("serendipity", "A word to try"), ("petrichor", "Another"), ("set", "The one with the most meanings")]), vec![(0, "Try".into())]);
    }
    (words.into_iter().take(40).map(|w| book(w.1, "")).collect(), vec![(0, "Looked up before".into())])
}

/// “define monarch”, typed on the first page.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if !a.world.has(Mode::Dictionary) {
        return;
    }
    let low = text.to_lowercase();
    let word = ["define ", "meaning of ", "definition of ", "what does "].iter().find_map(|p| low.strip_prefix(p));
    if let Some(w) = word.map(|w| w.trim_end_matches(['?', '.']).trim_end_matches(" mean").trim()).filter(|w| !w.is_empty()) {
        // Before a translation of the same words.
        out.splice(0..0, meanings(a, w).0);
    }
}
