//! The rows that features share, and which list a mode gets.

use crate::{features, help};
use crate::item::*;
use crate::launcher::{App, search};
use crate::ui::glyphs::Glyph;
use crate::ui::pics;
use engine::files::Item;
use engine::mime;
use engine::search::{fold, score};
use paint::canvas::Color;

/// An application's words, ready to compare.
pub struct Names {
    pub(crate) name: String,
    generic: String,
    words: Vec<String>,
    id: String,
    pub(crate) actions: Vec<String>,
}

impl Names {
    pub fn of(a: &engine::apps::App) -> Names {
        let id = a.id.trim_end_matches(".desktop").rsplit('.').next().unwrap_or("");
        Names {
            name: fold(&a.name),
            generic: fold(&a.generic),
            words: a.keywords.split([';', ',']).map(|w| fold(w.trim())).filter(|w| !w.is_empty()).collect(),
            id: fold(id),
            actions: a.actions.iter().map(|x| fold(&x.name)).collect(),
        }
    }

    pub(crate) fn score(&self, q: &str) -> f32 {
        let word = |w: &str, k: f32| if w.starts_with(q) { k } else { 0.0 };
        let mut s = score(q, &self.name);
        s = s.max(score(q, &self.generic) * 0.85).max(score(q, &self.id) * 0.8);
        if q.len() > 2 {
            s = self.words.iter().fold(s, |s, w| s.max(word(w, 62.0)));
        }
        s
    }
}

pub fn app_row(a: &App, i: usize) -> Row {
    let p = &a.apps[i];
    row(format!("app:{}", p.id), Icon::Theme(vec![p.icon.clone()]), p.name.clone(), "", What::App(i))
}

pub fn file_row(i: Item) -> Row {
    let names = if i.dir { folder_icons(&i.path) } else { mime::icons_of(&i.path) };
    let icon = if i.dir || !pics::has_photo(&i.path) { Icon::Theme(names) } else { Icon::File(i.path.clone(), names) };
    row(format!("file:{}", i.path), icon, i.name.clone(), i.place(), What::File(i))
}

pub fn folder_icons(path: &str) -> Vec<String> {
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let special = match name {
        "Downloads" => "folder-download",
        "Documents" => "folder-documents",
        "Pictures" => "folder-pictures",
        "Music" => "folder-music",
        "Videos" => "folder-videos",
        "Desktop" => "user-desktop",
        _ => "folder",
    };
    vec![special.into(), "folder".into(), "inode-directory".into()]
}

pub fn place_row(p: &engine::files::Place) -> Row {
    let mut r = file_row(Item { path: p.path.clone(), name: p.name.clone(), dir: true });
    r.icon = Icon::Theme(vec![p.icon.into(), "folder".into()]);
    r.note = Some(engine::dirs::short(&p.path)).filter(|n| *n != p.name).unwrap_or_default();
    r
}

/// The chips above the list.
pub fn tabs(a: &App) -> Vec<String> {
    features::of(a.mode).map_or_else(Vec::new, |f| f.tabs(a))
}

pub type List = (Vec<Row>, Vec<(usize, String)>);
/// A list without headings.
pub fn flat(rows: Vec<Row>) -> List {
    (rows, Vec::new())
}

pub fn build(a: &App) -> List {
    let q = a.field.text.trim();
    match a.mode {
        Mode::Home => search::all(a, q),
        Mode::Help => help::list(q),
        m => features::of(m).map_or_else(Default::default, |f| f.rows(a, q)),
    }
}

pub fn tint(m: Mode) -> (Glyph, Color) {
    if m == Mode::Graph {
        return (Glyph::Graph, Color::rgb(0xff5d8f));
    }
    m.about().map_or((Glyph::Search, Color::WHITE), |m| (m.glyph, m.color))
}

pub fn row(id: impl Into<String>, icon: Icon, title: impl Into<String>, note: impl Into<String>, what: What) -> Row {
    Row { id: id.into(), icon, title: title.into(), note: note.into(), side: String::new(), what }
}

pub fn of(m: Mode, title: impl Into<String>, note: impl Into<String>, what: What) -> Row {
    let (g, c) = tint(m);
    row("", Icon::Line(g, c), title, note, what)
}

/// Things to try, each of which types itself.
pub fn examples(m: Mode, list: &[(&str, &str)]) -> Vec<Row> {
    list.iter().map(|(t, n)| of(m, *t, *n, What::Try(m, (*t).into()))).collect()
}
