use crate::item::{Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, app_row};
use crate::prefs;
use engine::apps::Category;
use engine::search::{fold, score};
use engine::time;

pub fn found_apps(a: &App, q: &str) -> Vec<(f32, Row)> {
    let actions = prefs::on(&a.set, "apps.actions");
    let now = time::now();
    let mut v = Vec::new();
    for (i, p) in a.apps.iter().enumerate().filter(|p| !p.1.hidden) {
        let s = a.names[i].score(q);
        if s >= 40.0 {
            v.push((s + a.usage.boost(&format!("app:{}", p.id), now) * 16.0, app_row(a, i)));
        }
        if q.len() < 3 || !actions {
            continue;
        }
        for (j, act) in p.actions.iter().enumerate() {
            let mut s = score(q, &a.names[i].actions[j]);
            // "firefox new" names both.
            if s < 60.0 {
                s = score(q, &format!("{} {}", a.names[i].name, a.names[i].actions[j])).min(70.0);
                if a.names[i].name.starts_with(q) || s < 60.0 {
                    continue;
                }
            }
            let mut r = app_row(a, i);
            (r.title, r.note, r.what) = (act.name.clone(), p.name.clone(), What::AppAction(i, j));
            r.id = format!("act:{}:{j}", p.id);
            v.push((s * 0.8, r));
        }
    }
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

pub fn programs(a: &App, q: &str) -> List {
    let tabs = tabs(a);
    let category = tabs.get(a.tab).filter(|_| a.tab > 0);
    let fits = |i: usize| !a.apps[i].hidden && category.is_none_or(|c| a.apps[i].category.name() == c);
    if !q.is_empty() {
        let v = found_apps(a, &fold(q)).into_iter().filter(|r| matches!(r.1.what, What::App(i) if fits(i))).map(|r| r.1).collect();
        return (v, Vec::new());
    }
    let mut all: Vec<usize> = (0..a.apps.len()).filter(|i| fits(*i)).collect();
    all.sort_by(|x, y| a.names[*x].name.cmp(&a.names[*y].name));
    let mut heads: Vec<(usize, String)> = Vec::new();
    for (n, i) in all.iter().enumerate() {
        let c = a.names[*i].name.chars().next().unwrap_or('#').to_ascii_uppercase();
        let c = if c.is_alphabetic() { c.to_string() } else { "#".into() };
        if heads.last().is_none_or(|h| h.1 != c) {
            heads.push((n, c));
        }
    }
    (all.into_iter().map(|i| app_row(a, i)).collect(), heads)
}

pub fn tabs(a: &App) -> Vec<String> {
    let has = |c: &Category| a.apps.iter().any(|p| p.category == *c && !p.hidden);
    std::iter::once("All".to_string()).chain(Category::ALL.iter().filter(|c| has(c)).map(|c| c.name().to_string())).collect()
}
