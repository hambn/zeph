//! What was used last, and what is likely wanted next.

use super::{RECENT, get};
use crate::item::{Mode, Row, What};
use crate::launcher::{App, rows};
use crate::prefs;
use crate::tools::clipboard::list::clips;
use crate::tools::library::list::library;
use crate::tools::system::list::panel_row;
use crate::tools::windows::list::windows;
use engine::apps::Category;
use engine::files::Item;
use engine::time;

/// Whether something is in a list of names or paths.
fn named(list: &[&str], r: &Row) -> bool {
    let name = name(r);
    list.iter().any(|n| n.eq_ignore_ascii_case(&r.title) || n.trim_end_matches('/') == name)
}

/// What something is called in such a list.
pub fn name(r: &Row) -> String {
    match &r.what {
        What::File(i) => engine::dirs::short(&i.path),
        _ => r.title.clone(),
    }
}

/// What was named in the settings, found again.
fn found(a: &App, n: &str) -> Option<Row> {
    let same = |t: &str| t.eq_ignore_ascii_case(n);
    if let Some(i) = a.world.apps.iter().position(|p| !p.hidden && (same(&p.name) || same(&p.id))) {
        return Some(rows::app_row(a, i));
    }
    let path = engine::dirs::long(n);
    if let Some(p) = a.tools.files.places.iter().find(|p| same(&p.name) || p.path == path) {
        return Some(rows::place_row(p));
    }
    if n.starts_with(['~', '/']) {
        let m = std::fs::metadata(&path).ok()?;
        return Some(rows::file_row(Item::new(path, m.is_dir())));
    }
    panels(a).find(|(_, i)| same(&a.tools.system.panels[*i].name)).map(|(_, i)| panel_row(a, i))
}

/// What the list holds, and its title.
pub(super) fn listed(a: &App) -> (&'static str, Vec<Row>) {
    match get(a, "home.list") {
        "Open windows" => ("Open windows", windows(a, "").into_iter().map(|r| r.1).collect()),
        "What you copied" if a.world.has(Mode::Clipboard) => ("Copied", clips(a, "").0),
        "Library" if a.world.has(Mode::Library) => ("Library", library(a, "").0),
        _ => ("Recent", recent(a)),
    }
}

/// What the list holds as well while little was used yet, and its title: the
/// places everyone has or, without folders, applications.
pub(super) fn filling(a: &App, there: &[Row], most: usize) -> (&'static str, Vec<Row>) {
    let kind = |k: &str| !prefs::off(&a.world.set, "home.kinds", k);
    let never = prefs::list(&a.world.set, "home.never");
    let new = |r: &Row| !named(&never, r) && !there.iter().any(|o| o.id == r.id);
    if kind("Folders") {
        let v: Vec<Row> = a.tools.files.places.iter().map(rows::place_row).filter(new).take(most).collect();
        if !v.is_empty() {
            return ("Places", v);
        }
    }
    let apps = if kind("Applications") { guesses(a) } else { Vec::new() };
    ("Applications", apps.into_iter().map(|i| rows::app_row(a, i)).filter(new).take(most).collect())
}

/// The pages of the desktop's settings, as they are counted.
fn panels(a: &App) -> impl Iterator<Item = (String, usize)> {
    let n = if a.world.has(Mode::System) { a.tools.system.panels.len() } else { 0 };
    a.tools.system.panels[..n].iter().enumerate().map(|(i, p)| (format!("panel:{}", p.id), i))
}

/// What was used last, whether here or elsewhere on the desktop.
pub(super) fn recent(a: &App) -> Vec<Row> {
    let kind = |k: &str| !prefs::off(&a.world.set, "home.kinds", k);
    let mut v: Vec<(u64, Row)> = Vec::new();
    for (i, p) in a.world.apps.iter().enumerate().filter(|p| !p.1.hidden && kind("Applications")) {
        let id = format!("app:{}", p.id);
        let t = a.world.usage.last(&id);
        if t > 0 {
            v.push((t, rows::app_row(a, i)));
        }
    }
    let mut files: Vec<(u64, Item)> = a.tools.files.recent.iter().map(|r| (r.1, r.0.clone())).collect();
    for path in a.world.usage.keys("file:") {
        let t = a.world.usage.last(&format!("file:{path}"));
        match files.iter_mut().find(|f| f.1.path == path) {
            Some(f) => f.0 = f.0.max(t),
            None => {
                if let Ok(m) = std::fs::metadata(path) {
                    files.push((t, Item::new(path.into(), m.is_dir())));
                }
            }
        }
    }
    files.retain(|f| kind(if f.1.dir { "Folders" } else { "Files" }));
    v.extend(panels(a).filter(|_| kind("System Settings")).map(|(id, i)| (a.world.usage.last(&id), panel_row(a, i))).filter(|r| r.0 > 0));
    v.extend(files.into_iter().map(|(t, i)| (t, a.tools.files.places.iter().find(|p| p.path == i.path).map_or_else(|| rows::file_row(i), rows::place_row))));
    let never = prefs::list(&a.world.set, "home.never");
    v.retain(|r| !named(&never, &r.1));
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.truncate(RECENT);
    v.into_iter().map(|(t, mut r)| {
        r.side = time::ago(t, &a.world.zone);
        r
    }).collect()
}

/// Of the kinds of program everyone needs, one each.
fn guesses(a: &App) -> Vec<usize> {
    const FIRST: [&str; 12] = ["browser", "filemanager", "terminal", "systemsettings", "editor", "mail", "music", "calculator", "image", "video", "software", "office"];
    let guess = |a: &engine::apps::App| {
        let s = format!("{} {} {} {}", a.id, a.generic, a.keywords, a.comment).to_lowercase().replace(' ', "");
        FIRST.iter().position(|k| s.contains(k)).unwrap_or(FIRST.len())
    };
    let mut rest: Vec<(usize, usize)> = a.world.apps.iter().enumerate().filter(|p| !p.1.hidden).map(|(i, p)| (guess(p), i)).collect();
    // What only repairs the system comes last.
    let repairs = |i: usize| a.world.apps[i].category == Category::System;
    rest.sort_by(|x, y| x.0.cmp(&y.0).then(repairs(x.1).cmp(&repairs(y.1))).then_with(|| a.world.apps[x.1].name.cmp(&a.world.apps[y.1].name)));
    // One of each kind first, so that three browsers do not come before a terminal.
    let mut seen = [0usize; FIRST.len() + 1];
    let mut v: Vec<(usize, usize, usize)> = rest.into_iter().map(|(k, i)| {
        seen[k] += 1;
        (seen[k], k, i)
    }).collect();
    v.sort();
    v.into_iter().map(|x| x.2).collect()
}

/// What is likely wanted now: by how often and how lately it was used, at this
/// time of the day, and after what was used just before. Less so what is open.
pub(super) fn suggestions(a: &App, near: &[String], most: usize) -> Vec<Row> {
    let (now, hour) = (time::now(), time::Local::now().hour);
    let order = get(a, "home.order");
    let before = a.world.last_used.as_ref().filter(|l| now.saturating_sub(l.1) < 900).map(|l| l.0.clone());
    let weight = |id: &str| {
        match order {
            "Most used" => return a.world.usage.count(id, now),
            "Used last" => return a.world.usage.last(id) as f32,
            _ => {}
        }
        let next = before.as_ref().map_or(0.0, |b| a.world.usage.weight(&format!("next:{b}\u{1}{id}"), now, hour));
        a.world.usage.weight(id, now, hour) + 1.5 * next
    };
    let open: Vec<&str> = a.tools.windows.open.iter().filter_map(|w| engine::apps::of_window(&a.world.apps, &w.app)).map(|p| p.id.as_str()).collect();
    let mut v: Vec<(f32, Row)> = Vec::new();
    for (i, p) in a.world.apps.iter().enumerate().filter(|p| !p.1.hidden) {
        let w = weight(&format!("app:{}", p.id)) * if order == "What fits now" && open.contains(&p.id.as_str()) { 0.35 } else { 1.0 };
        if w > 0.0 {
            v.push((w, rows::app_row(a, i)));
        }
    }
    for (id, i) in panels(a) {
        let w = weight(&id) * 0.8;
        if w > 1.6 {
            v.push((w, panel_row(a, i)));
        }
    }
    for path in a.world.usage.keys("file:") {
        let w = weight(&format!("file:{path}")) * 0.8;
        // Once is chance; twice is a habit.
        if w > 1.6
            && let Ok(m) = std::fs::metadata(path) {
                v.push((w, a.tools.files.places.iter().find(|p| p.path == path).map_or_else(|| rows::file_row(Item::new(path.into(), m.is_dir())), rows::place_row)));
            }
    }
    let (first, never) = (prefs::list(&a.world.set, "home.first"), prefs::list(&a.world.set, "home.never"));
    let mut out: Vec<Row> = first.iter().filter_map(|n| found(a, n)).take(most).collect();
    let kept = out.len();
    v.retain(|r| !near.contains(&r.1.id) && !named(&never, &r.1) && !out.iter().any(|o| o.id == r.1.id));
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.extend(v.into_iter().take(most - kept).map(|r| r.1));
    for i in guesses(a) {
        if out.len() >= most {
            break;
        }
        let r = rows::app_row(a, i);
        if !near.contains(&r.id) && !named(&never, &r) && !out.iter().any(|o| o.id == r.id) {
            out.push(r);
        }
    }
    if order == "Name" {
        out[kept..].sort_by_key(|r| r.title.to_lowercase());
    }
    out
}
