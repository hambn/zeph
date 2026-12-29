//! Finding a page of the desktop's own settings. Each system says which there are.

use crate::search;
use host::system::Panel;

/// How well it fits what was typed, which is folded already.
pub fn score(p: &Panel, q: &str) -> f32 {
    let s = search::score(q, &p.title);
    if q.chars().count() < 3 {
        return if p.title.starts_with(q) { s } else { 0.0 };
    }
    // Letters scattered over a name are no reason to show a page.
    let mut s = if s >= 55.0 { s } else { 0.0 };
    for w in &p.other {
        s = s.max(if w == q { 74.0 } else if w.starts_with(q) { 68.0 } else if w.contains(&format!(" {q}")) { 60.0 } else { 0.0 });
    }
    if p.text.starts_with(q) || p.text.contains(&format!(" {q}")) {
        s = s.max(58.0);
    }
    // What only informs comes after what can be set, and Windows' old
    // Control Panel after its settings.
    let by = p.line.first().map_or("", |l| l);
    s - if by == "kinfocenter" { 6.0 } else if by.starts_with("shell:") { 15.0 } else { 0.0 }
}
