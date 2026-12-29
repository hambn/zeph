use crate::features::clipboard::list::first_line;
use crate::item::{Act, Icon, Row, What, action};
use crate::launcher::App;
use crate::launcher::rows::{List, row};
use crate::ui::glyphs::Glyph;
use engine::search::{fold, score};
use engine::time;
use paint::canvas::Color;

pub fn kept_row(k: &engine::library::Kept, words: &str) -> Row {
    let icon = if k.link() { Icon::Line(Glyph::Link, Color::rgb(0x60a5fa)) } else { Icon::Line(Glyph::Text, Color::rgb(0xfacc15)) };
    let note = if words.is_empty() { first_line(&k.text).to_string() } else { words.to_string() };
    row(format!("kept:{}", k.word), icon, &k.word, note, What::Kept(k.word.clone(), words.into()))
}

pub fn library(a: &App, q: &str) -> List {
    let keep = |w: &str, t: &str| {
        let old = a.kept(w).is_some();
        let name = engine::library::word(w);
        let what = What::Idea(vec![action(Glyph::Star, if old { "Replace it" } else { "Keep it" }, "Enter", Act::Shelve(name.clone(), Some(t.into())))]);
        row("", Icon::Line(Glyph::Star, Color::rgb(0xfacc15)), format!("{} “{name}”", if old { "Replace" } else { "Keep as" }), first_line(t), what)
    };
    if let Some(t) = &a.features.library.naming {
        return match q {
            "" => (vec![row("", Icon::Line(Glyph::Star, Color::rgb(0xfacc15)), "Type a word for it", first_line(t), What::Idea(Vec::new()))], Vec::new()),
            _ => (vec![keep(q, t)], Vec::new()),
        };
    }
    let (word, rest) = q.split_once(' ').map_or((q, ""), |(w, r)| (w, r.trim()));
    let mut v: Vec<(f32, Row)> = a.features.library.kept.iter().filter_map(|k| {
        let s = if q.is_empty() { a.usage.boost(&format!("kept:{}", k.word), time::now()) } else { score(&fold(q), &k.word).max(score(&fold(q), &fold(&k.text)) - 10.0) };
        (q.is_empty() || s > 40.0).then(|| (s, kept_row(k, "")))
    }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Row> = v.into_iter().map(|r| r.1).collect();
    if !rest.is_empty() {
        if let Some(k) = a.kept(word).filter(|k| k.asks()) {
            out.insert(0, kept_row(k, rest));
        }
        out.push(keep(word, rest));
    }
    (out, Vec::new())
}
