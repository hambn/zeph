use crate::item::{Icon, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, row};
use crate::ui::glyphs::Glyph;
use engine::search::fold;
use engine::time;
use paint::canvas::Color;

/// What asks for a process to be ended.
pub const ENDS: [&str; 2] = ["kill ", "end "];

pub fn panel_row(a: &App, i: usize) -> Row {
    let p = &a.features.system.panels[i];
    row(format!("panel:{}", p.id), Icon::Theme(vec![p.icon.clone(), "preferences-system".into(), "systemsettings".into(), "org.gnome.Settings".into()]), &p.name, &p.about, What::Panel(i))
}

/// The desktop's settings that fit, best first.
pub fn panels(a: &App, q: &str) -> Vec<(f32, Row)> {
    let now = time::now();
    let mut v: Vec<(f32, Row)> = a.features.system.panels.iter().enumerate().filter_map(|(i, p)| {
        let s = engine::panels::score(p, q);
        (s > 0.0).then(|| (s + a.usage.boost(&format!("panel:{}", p.id), now) * 16.0, panel_row(a, i)))
    }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v
}

/// All of them, as the settings group them.
pub fn system(a: &App, q: &str) -> List {
    if !q.is_empty() {
        return (panels(a, &fold(q)).into_iter().map(|r| r.1).collect(), Vec::new());
    }
    let mut heads: Vec<(usize, String)> = Vec::new();
    for (i, p) in a.features.system.panels.iter().enumerate() {
        if heads.last().is_none_or(|h| h.1 != p.group) {
            heads.push((i, p.group.clone()));
        }
    }
    ((0..a.features.system.panels.len()).map(|i| panel_row(a, i)).collect(), heads)
}

/// "kill firefox" and "brightness 40", on the first page.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    let low = text.to_lowercase();
    if let Some(q) = ENDS.iter().find_map(|p| low.strip_prefix(p)).map(str::trim).filter(|q| !q.is_empty()) {
        let list = a.features.system.processes.iter().filter(|p| p.0.to_lowercase().contains(q)).take(6);
        out.extend(list.map(|(n, ids, size)| {
            let icon = engine::apps::of_window(&a.apps, n).map_or(Icon::Line(Glyph::Close, Color::rgb(0xff7a7a)), |p| Icon::Theme(vec![p.icon.clone()]));
            let many = if ids.len() == 1 { "1 process".into() } else { format!("{} processes", ids.len()) };
            row("", icon, format!("End {n}"), format!("{many}, {}", engine::files::size(*size)), What::Process(n.clone(), ids.clone(), *size))
        }));
    }
    let level = low.strip_prefix("screen ").unwrap_or(&low).strip_prefix("brightness ").and_then(|v| v.trim().trim_end_matches('%').parse::<u32>().ok());
    if let Some(v) = level.filter(|v| *v <= 100) {
        out.push(row("", Icon::Line(Glyph::Sun, Color::rgb(0xffcc4d)), format!("Set brightness to {v}%"), "Every screen that can", What::Brightness(v)));
    }
}
