//! Icons from the theme the desktop is set to.

use crate::dirs;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Folder {
    path: PathBuf,
    size: u32,
    scalable: bool,
    /// The file names inside, without their endings.
    files: HashMap<Box<str>, u8>,
}

struct Theme {
    folders: Vec<Folder>,
    others: Vec<PathBuf>,
}

static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();

/// The icon theme the desktop is set to.
fn chosen() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(t) = std::env::var("ZEPH_ICONS") {
        v.push(t);
    }
    let read = |p: &str| std::fs::read_to_string(dirs::config().join(p)).unwrap_or_default();
    let kde = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().contains("KDE");
    let pick = |text: &str, group: &str, key: &str| {
        let mut inside = false;
        text.lines().find_map(|l| {
            if l.starts_with('[') {
                inside = l == group;
            }
            l.strip_prefix(key).filter(|_| inside).map(|v| v.trim_matches(['=', ' ', '"']).to_string())
        })
    };
    let q = pick(&read("kdeglobals"), "[Icons]", "Theme");
    let g = pick(&read("gtk-3.0/settings.ini"), "[Settings]", "gtk-icon-theme-name");
    v.extend(if kde { [q, g] } else { [g, q] }.into_iter().flatten());
    v.extend(["breeze-dark", "Papirus-Dark", "Adwaita"].map(String::from));
    v
}

fn themes() -> &'static [Theme] {
    THEMES.get_or_init(|| {
        let mut bases: Vec<PathBuf> = vec![dirs::home().join(".icons")];
        bases.extend(dirs::data().into_iter().map(|d| d.join("icons")));
        let mut names: Vec<String> = Vec::new();
        let mut todo = chosen();
        todo.reverse();
        let mut themes = Vec::new();
        let mut last = Vec::new();
        while let Some(n) = todo.pop() {
            if names.contains(&n) || names.len() > 8 {
                continue;
            }
            names.push(n.clone());
            let Some(index) = bases.iter().find_map(|b| std::fs::read_to_string(b.join(&n).join("index.theme")).ok()) else { continue };
            for p in index.lines().find_map(|l| l.strip_prefix("Inherits=")).unwrap_or("").split(',').rev() {
                if !p.is_empty() && p != "hicolor" {
                    todo.push(p.trim().to_string());
                }
            }
            let t = Theme { folders: folders(&bases, &n, &index), others: others(&bases, &n, &index) };
            if n == "hicolor" { last.push(t) } else { themes.push(t) }
        }
        if let Some(index) = bases.iter().find_map(|b| std::fs::read_to_string(b.join("hicolor/index.theme")).ok()) {
            last.push(Theme { folders: folders(&bases, "hicolor", &index), others: Vec::new() });
        }
        themes.append(&mut last);
        themes
    })
}

/// The folders worth looking in: icons for apps, places, file types and
/// devices, at sizes that can fill a list or a details page.
fn folders(bases: &[PathBuf], theme: &str, index: &str) -> Vec<Folder> {
    let mut out: Vec<Folder> = Vec::new();
    let mut cur: Option<(String, u32, bool, u32)> = None;
    let mut done: Vec<(String, u32, bool)> = Vec::new();
    for l in index.lines().chain(["[end]"]) {
        if let Some(g) = l.strip_prefix('[') {
            if let Some((d, size, scalable, factor)) = cur.take() {
                let useful = ["apps", "places", "mimetypes", "devices", "categories", "applications", "preferences"].iter().any(|k| d.split('/').any(|p| p == *k));
                if useful && factor == 1 && (size >= 32 || scalable) {
                    done.push((d, size, scalable));
                }
            }
            cur = Some((g.trim_end_matches(']').to_string(), 0, false, 1));
        } else if let (Some(c), Some((k, v))) = (&mut cur, l.split_once('=')) {
            match k {
                "Size" => c.1 = v.trim().parse().unwrap_or(0),
                "Type" => c.2 = v.trim() == "Scalable",
                "Scale" => c.3 = v.trim().parse().unwrap_or(1),
                _ => {}
            }
        }
    }
    for b in bases {
        for (d, size, scalable) in &done {
            let path = b.join(theme).join(d);
            let Ok(list) = std::fs::read_dir(&path) else { continue };
            let files = list
                .flatten()
                .filter_map(|e| {
                    let n = e.file_name().into_string().ok()?;
                    let (stem, ext) = n.rsplit_once('.')?;
                    let k = EXT.iter().position(|x| *x == ext)? as u8;
                    Some((stem.into(), k))
                })
                .collect();
            out.push(Folder { path, size: *size, scalable: *scalable, files });
        }
    }
    out
}

/// The rest of a theme's folders, the largest drawings first.
fn others(bases: &[PathBuf], theme: &str, index: &str) -> Vec<PathBuf> {
    let list = index.lines().find_map(|l| l.strip_prefix("Directories=")).unwrap_or("");
    let mut v: Vec<(u32, PathBuf)> = Vec::new();
    for d in list.split(',').map(str::trim).filter(|d| !d.contains('@') && !d.contains("actions") && !d.contains("animations")) {
        let size = d.split(['/', 'x']).find_map(|p| p.parse().ok()).unwrap_or(0);
        v.extend(bases.iter().map(|b| b.join(theme).join(d)).filter(|p| p.is_dir()).map(|p| (size, p)));
    }
    v.sort_by_key(|d| std::cmp::Reverse(d.0));
    v.into_iter().map(|d| d.1).collect()
}

const EXT: [&str; 3] = ["svg", "png", "svgz"];

pub fn search(name: &str, size: u32) -> Option<PathBuf> {
    let name = name.strip_suffix(".png").or(name.strip_suffix(".svg")).unwrap_or(name);
    for t in themes() {
        // Drawings scale; for pictures the next size up is best.
        let best = t.folders.iter().filter_map(|f| f.files.get(name).map(|e| (f, *e))).min_by_key(|(f, e)| {
            let vector = *e != 1;
            match (f.size >= size, vector) {
                _ if f.scalable && vector => 0,
                (true, _) => f.size - size + 1,
                (false, true) => size - f.size + 2,
                (false, false) => (size - f.size) * 4 + 500,
            }
        });
        if let Some((f, e)) = best {
            return Some(f.path.join(format!("{name}.{}", EXT[e as usize])));
        }
    }
    // A few are drawn only small, in folders that are not worth keeping.
    if let Some(p) = themes().iter().flat_map(|t| &t.others).map(|d| d.join(format!("{name}.svg"))).find(|p| p.is_file()) {
        return Some(p);
    }
    for d in ["/usr/share/pixmaps"] {
        for e in ["svg", "png"] {
            let p = Path::new(d).join(format!("{name}.{e}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}
