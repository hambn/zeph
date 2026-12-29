//! How a search for files is narrowed: by kind, size, folder and age.

use crate::launcher::App;
use crate::launcher::filters::{self, Filter, MB};
use Filter::*;
use engine::files;
use engine::search::fold;

/// ">10mb", "<500k"
fn amount(w: &str) -> Option<Filter> {
    let (more, n) = if let Some(n) = w.strip_prefix('>') { (true, n) } else { (false, w.strip_prefix('<')?) };
    let n = n.to_lowercase();
    let end = n.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(n.len());
    let v: f64 = n[..end].parse().ok()?;
    let k = match n[end..].trim_end_matches('b') {
        "k" => 1e3,
        "m" | "" => 1e6,
        "g" => 1e9,
        _ => return None,
    };
    let v = (v * k) as u64;
    Some(if more { Over(v) } else { Under(v) })
}

/// ".pdf"
pub fn ending(w: &str) -> Option<Filter> {
    w.strip_prefix('.').filter(|e| (1..=9).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric())).map(|e| Ext(e.to_lowercase()))
}

pub fn sure(w: &str) -> Option<Filter> {
    ending(w).or_else(|| amount(w))
}

/// Places to search in: not the trash, which is not listed.
fn places(a: &App) -> impl Iterator<Item = &files::Place> {
    a.tools.files.places.iter().filter(|p| p.icon != "user-trash")
}

pub fn maybe(a: &App, q: &str) -> Option<Filter> {
    let place = || places(a).find(|p| q.len() > 2 && fold(&p.name).starts_with(q)).map(|p| In(p.path.clone()));
    files::endings().iter().any(|e| e == q).then(|| Ext(q.to_string())).or_else(|| filters::time(q)).or_else(place)
}

pub fn offers(a: &App) -> Vec<Filter> {
    let mut v: Vec<Filter> = filters::times().collect();
    v.extend([Over(100 * MB), Over(1000 * MB)]);
    v.extend(places(a).take(8).map(|p| In(p.path.clone())));
    v.extend(files::endings().iter().cloned().map(Ext));
    v
}
