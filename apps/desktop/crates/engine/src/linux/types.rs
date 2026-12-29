//! File types, from the shared list every desktop uses.

use crate::apps::App;
use crate::dirs;
use crate::mime::{UNKNOWN, is_text};
use std::collections::HashMap;
use std::sync::OnceLock;

static GLOBS: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Endings with their types; a whole name begins with `=`.
pub fn globs() -> &'static HashMap<String, String> {
    GLOBS.get_or_init(|| {
        let mut m: HashMap<String, (u32, String)> = HashMap::new();
        for d in dirs::data() {
            for l in std::fs::read_to_string(d.join("mime/globs2")).unwrap_or_default().lines() {
                let mut f = l.split(':');
                let (Some(w), Some(mime), Some(g)) = (f.next().and_then(|w| w.parse::<u32>().ok()), f.next(), f.next()) else { continue };
                let g = g.strip_prefix("*.").map(|e| e.to_lowercase()).unwrap_or_else(|| format!("={g}"));
                if g.contains(['*', '[']) {
                    continue;
                }
                if m.get(&g).is_none_or(|o| o.0 < w) {
                    m.insert(g, (w, mime.to_string()));
                }
            }
        }
        m.into_iter().map(|(k, v)| (k, v.1)).collect()
    })
}

/// The two words of every line of a file of the shared list.
fn pairs(file: &str, between: char) -> Vec<(String, String)> {
    let texts = dirs::data().into_iter().filter_map(|d| std::fs::read_to_string(d.join("mime").join(file)).ok());
    texts.flat_map(|t| t.lines().filter_map(|l| l.split_once(between)).map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>()).collect()
}

/// The icon a type shares with others like it: "package-x-generic".
pub fn generic_icon(mime: &str) -> &'static str {
    static ICONS: OnceLock<HashMap<String, String>> = OnceLock::new();
    ICONS.get_or_init(|| pairs("generic-icons", ':').into_iter().collect()).get(mime).map_or("", |i| i)
}

/// Whether one type is a special case of another, as JSON is of plain text.
pub fn is_a(mime: &str, of: &str) -> bool {
    static PARENTS: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    let parents = PARENTS.get_or_init(|| {
        let mut m: HashMap<String, Vec<String>> = HashMap::new();
        for (kind, parent) in pairs("subclasses", ' ') {
            m.entry(kind).or_default().push(parent);
        }
        m
    });
    let (mut todo, mut seen) = (vec![mime], Vec::new());
    while let Some(m) = todo.pop() {
        if m == of {
            return true;
        }
        if !seen.contains(&m) {
            seen.push(m);
            todo.extend(parents.get(m).into_iter().flatten().map(String::as_str));
        }
    }
    false
}

/// Icon names to try for a file, best first.
pub fn icons_of(path: &str) -> Vec<String> {
    icons(crate::mime::of(path))
}

fn icons(mime: &str) -> Vec<String> {
    let base = mime.split('/').next().unwrap_or("");
    // The icon for "just bytes" is a question mark; a sheet of paper is kinder.
    let mut v = if mime == UNKNOWN { vec!["text-plain".into()] } else { vec![mime.replace('/', "-")] };
    if mime == "text/x-typescript" {
        v.extend(["application-typescript".into(), "text-javascript".into(), "application-javascript".into()]);
    }
    if mime.contains("zip") || mime.contains("compress") || mime.contains("tar") || mime.contains("7z") || mime.contains("rar") {
        v.push("application-x-archive".into());
    }
    v.push(format!("{base}-x-generic"));
    if base == "text" || mime.contains("json") || mime.contains("xml") || mime.contains("script") {
        v.push("text-x-generic".into());
        v.push("text-plain".into());
    }
    v.push("text-plain".into());
    v.push("unknown".into());
    v.push("application-octet-stream".into());
    v
}

/// "PNG image", "PDF document".
pub fn describe(mime: &str, name: &str) -> String {
    let xml = dirs::data().iter().find_map(|d| std::fs::read_to_string(d.join("mime").join(format!("{mime}.xml"))).ok());
    if let Some(c) = xml.as_deref().and_then(|x| x.split_once("<comment>")?.1.split_once("</comment>")).map(|c| c.0) {
        let mut it = c.chars();
        return it.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + it.as_str()).replace("&amp;", "&");
    }
    match name.rsplit_once('.') {
        Some((_, e)) if e.len() < 6 => format!("{} file", e.to_uppercase()),
        _ => "File".into(),
    }
}

fn list(path: &std::path::Path, group: &str, mime: &str) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut inside = false;
    for l in text.lines() {
        if l.starts_with('[') {
            inside = l.trim() == group;
        } else if inside {
            if let Some(v) = l.strip_prefix(mime).and_then(|r| r.trim_start().strip_prefix('=')) {
                return v.split(';').filter(|s| !s.is_empty()).map(|s| s.trim().trim_end_matches(".desktop").to_string()).collect();
            }
        }
    }
    Vec::new()
}

/// The one that opens this file when nothing else is asked for.
pub fn opener<'a>(apps: &'a [App], path: &str, dir: bool) -> Option<&'a App> {
    openers(apps, path, dir).into_iter().next()
}

/// Applications that open this file, the default one first.
pub fn openers<'a>(apps: &'a [App], path: &str, dir: bool) -> Vec<&'a App> {
    let mime = if dir { "inode/directory" } else { crate::mime::of(path) };
    let mut ids: Vec<String> = Vec::new();
    let mut types = vec![mime.to_string()];
    if is_text(mime) && mime != "text/plain" {
        types.push("text/plain".into());
    }
    let mut lists: Vec<std::path::PathBuf> = vec![dirs::config().join("mimeapps.list")];
    lists.extend(dirs::data().iter().map(|d| d.join("applications/mimeapps.list")));
    for t in &types {
        for l in &lists {
            ids.extend(list(l, "[Default Applications]", t));
        }
        for l in &lists {
            ids.extend(list(l, "[Added Associations]", t));
        }
    }
    let removed: Vec<String> = lists.iter().flat_map(|l| list(l, "[Removed Associations]", mime)).collect();
    let mut out: Vec<&App> = Vec::new();
    for id in &ids {
        if let Some(a) = apps.iter().find(|a| a.id == *id) {
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    for t in &types {
        for a in apps.iter().filter(|a| !a.hidden && a.mimes.iter().any(|m| m == t)) {
            if !out.contains(&a) && !removed.contains(&a.id) {
                out.push(a);
            }
        }
    }
    out
}
