use crate::item::Row;
use crate::launcher::App;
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

pub fn files(a: &App, q: &str) -> List {
    if let Some(v) = walked(q) {
        return (v, Vec::new());
    }
    if !q.is_empty() || a.tab > 0 || !a.filters.is_empty() {
        return (a.tools.files.found.iter().cloned().map(file_row).collect(), Vec::new());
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
