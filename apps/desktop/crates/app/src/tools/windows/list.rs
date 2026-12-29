use crate::item::{Icon, Mode, Row, What};
use crate::launcher::App;
use crate::launcher::filters::Filter;
use crate::launcher::rows::row;
use engine::search::{fold, score};

pub fn window_icon(a: &App, w: &host::Window) -> Icon {
    match engine::apps::of_window(&a.world.apps, &w.app) {
        Some(p) => Icon::Theme(vec![p.icon.clone()]),
        None => Icon::Theme(vec![w.app.clone(), w.app.to_lowercase(), "application-x-executable".into()]),
    }
}

pub fn window_app(a: &App, w: &host::Window) -> String {
    engine::apps::of_window(&a.world.apps, &w.app).map_or(w.app.clone(), |p| p.name.clone())
}

pub fn windows(a: &App, q: &str) -> Vec<(f32, Row)> {
    let q = fold(q);
    let mut v = Vec::new();
    for w in &a.tools.windows.open {
        let app = window_app(a, w);
        if a.filters.iter().any(|f| !matches!(f, Filter::Of(n) if *n == app)) && a.mode == Mode::Windows {
            continue;
        }
        let s = if q.is_empty() { 100.0 } else { score(&q, &fold(&w.title)).max(score(&q, &fold(&app))) };
        if s >= 40.0 {
            let mut r = row(format!("window:{}", w.id), window_icon(a, w), if w.title.is_empty() { app.clone() } else { w.title.clone() }, app, What::Window(w.clone()));
            r.side = if w.minimized { "Minimised".into() } else if w.active { "Active".into() } else { w.desktop.clone() };
            v.push((s, r));
        }
    }
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

/// The applications that have windows open.
pub fn open_apps(a: &App) -> Vec<String> {
    let mut v: Vec<String> = a.tools.windows.open.iter().map(|w| window_app(a, w)).collect();
    v.sort();
    v.dedup();
    v
}
