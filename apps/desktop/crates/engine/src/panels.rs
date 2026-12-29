//! One page of the desktop's own settings. Each system says which there are.

use crate::search::score;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    pub id: String,
    pub name: String,
    pub about: String,
    pub icon: String,
    /// Where System Settings shows it.
    pub group: String,
    /// What opens it.
    pub line: Vec<String>,
    /// Folded, to compare with.
    pub title: String,
    pub other: Vec<String>,
    pub text: String,
    /// Where it comes in the order of the settings.
    pub place: (u32, String),
}

impl Panel {
    /// How well it fits what was typed, which is folded already.
    pub fn score(&self, q: &str) -> f32 {
        let s = score(q, &self.title);
        if q.chars().count() < 3 {
            return if self.title.starts_with(q) { s } else { 0.0 };
        }
        // Letters scattered over a name are no reason to show a page.
        let mut s = if s >= 55.0 { s } else { 0.0 };
        for w in &self.other {
            s = s.max(if w == q { 74.0 } else if w.starts_with(q) { 68.0 } else if w.contains(&format!(" {q}")) { 60.0 } else { 0.0 });
        }
        if self.text.starts_with(q) || self.text.contains(&format!(" {q}")) {
            s = s.max(58.0);
        }
        // What only informs comes after what can be set, and Windows' old
        // Control Panel after its settings.
        let by = self.line.first().map_or("", |l| l);
        s - if by == "kinfocenter" { 6.0 } else if by.starts_with("shell:") { 15.0 } else { 0.0 }
    }
}
