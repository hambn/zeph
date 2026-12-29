use crate::item::Row;
use crate::launcher::App;
use engine::files::Hit;
use crate::launcher::rows::{List, file_row, place_row};

/// "~/Doc", "/usr/" and "C:\Users\" list what is there.
pub fn walked(text: &str) -> Option<Vec<Row>> {
    let text = engine::dirs::ours(text);
    let path = match text.strip_prefix('~') {
        Some(r) if r.is_empty() || r.starts_with('/') => engine::dirs::home().to_string_lossy().into_owned() + r,
        _ if std::path::Path::new(&text).has_root() => text.clone(),
        _ => return None,
    };
    let (dir, start) = if text == "~" { (path.as_str(), "") } else { path.rsplit_once('/')? };
    let start = start.to_lowercase();
    let v = engine::files::list(if dir.is_empty() { "/" } else { dir }, start.starts_with('.'));
    Some(v.into_iter().filter(|i| i.name.to_lowercase().starts_with(&start)).take(200).map(file_row).collect())
}

pub const DETAILS: &str = "Details";
pub const INSIDE: &str = "Inside files";

/// A file with the line it was found for.
fn row(h: &Hit) -> Row {
    let mut r = file_row(h.item.clone());
    r.side = h.item.place().rsplit('/').next().unwrap_or("").to_string();
    r.note = h.line.clone();
    r
}

/// Those that were found for this. While the next search is under way, those
/// stay that have it too.
fn found_for<'a>(v: &'a [Hit], what: &'a str, q: &str) -> impl Iterator<Item = &'a Hit> {
    let same = what == q;
    let low = q.to_lowercase();
    v.iter().filter(move |h| same || h.line.to_lowercase().contains(&low))
}

fn is_listed(a: &App, h: &Hit) -> bool {
    a.tools.files.found.files.iter().any(|i| i.path == h.item.path)
}

/// Files that say this about themselves, but for those found by their names.
pub fn by_details(a: &App, q: &str) -> Vec<Row> {
    let f = &a.tools.files;
    found_for(&f.found.details, &f.found_for, q).filter(|h| !is_listed(a, h)).map(row).collect()
}

/// Files with these words in them, but for those that are listed already.
pub fn inside(a: &App, q: &str) -> Vec<Row> {
    let f = &a.tools.files;
    let had = |h: &Hit| is_listed(a, h) || f.found.details.iter().any(|d| d.item == h.item);
    found_for(&f.inside, &f.inside_for, q).filter(|h| !had(h)).map(row).collect()
}

pub fn files(a: &App, q: &str) -> List {
    if let Some(v) = walked(q) {
        return (v, Vec::new());
    }
    if !q.is_empty() || a.tab > 0 || !a.filters.is_empty() {
        let found = &a.tools.files.found;
        let details = by_details(a, q);
        let sure = if details.is_empty() { found.files.len() } else { found.sure };
        let (first, late) = found.files.split_at(sure.min(found.files.len()));
        let of = |v: &[engine::files::Item]| v.iter().cloned().map(file_row).collect::<Vec<_>>();
        let (mut rows, mut heads) = (of(first), Vec::new());
        for (head, more) in [(DETAILS, details), ("More files", of(late)), (INSIDE, inside(a, q))] {
            if !more.is_empty() {
                heads.push((rows.len(), head.to_string()));
                rows.extend(more);
            }
        }
        return (rows, heads);
    }
    let mut rows: Vec<Row> = a.tools.files.places.iter().map(place_row).collect();
    let mut heads = vec![(0, "Places".to_string())];
    if !a.tools.files.recent.is_empty() {
        heads.push((rows.len(), "Recent".into()));
        rows.extend(a.tools.files.recent.iter().map(|r| file_row(r.0.clone())));
    }
    (rows, heads)
}

pub fn tabs() -> Vec<String> {
    std::iter::once("All").chain(engine::kinds::Kind::ALL.iter().map(|k| k.name())).map(String::from).collect()
}
