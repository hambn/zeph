use crate::desk;
use crate::item::{Icon, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, row};
use engine::emoji::{self, Set};
use engine::time;

/// Every emoji this system can show.
pub fn set(a: &App) -> &'static Set {
    emoji::set(|s| {
        s.add(desk::system().emoji());
        if let Some(font) = a.kit.fonts.emoji() {
            s.all.retain(|e| font.has(e.text));
        }
    })
}

pub fn emoji_row(a: &App, i: u16) -> Row {
    let e = &set(a).all[i as usize];
    row(format!("emoji:{}", e.text), Icon::Emoji(e.toned(a.tools.emoji.tone)), e.name, "", What::Emoji(i))
}

pub fn emojis(a: &App, q: &str) -> List {
    let set = set(a);
    if !q.is_empty() {
        return (set.find(q, 200).into_iter().map(|i| emoji_row(a, i)).collect(), Vec::new());
    }
    let (mut rows, mut heads): List = Default::default();
    if a.tab == 0 {
        let now = time::now();
        let mut used: Vec<(f32, &str)> = a.world.usage.keys("emoji:").map(|k| (a.world.usage.count(&format!("emoji:{k}"), now), k)).collect();
        used.sort_by(|a, b| b.0.total_cmp(&a.0));
        rows.extend(used.iter().take(14).filter_map(|u| set.all.iter().position(|e| e.text == u.1)).map(|i| {
            // These appear again below, where they must not be taken for this.
            let mut r = emoji_row(a, i as u16);
            r.id += "+";
            r
        }));
        if !rows.is_empty() {
            heads.push((0, "Often used".into()));
        }
    }
    for (g, name) in set.groups.iter().enumerate().filter(|g| a.tab == 0 || g.0 + 1 == a.tab) {
        heads.push((rows.len(), name.to_string()));
        rows.extend(set.all.iter().enumerate().filter(|e| e.1.group as usize == g).map(|e| emoji_row(a, e.0 as u16)));
    }
    (rows, heads)
}

pub fn tabs(a: &App) -> Vec<String> {
    if !a.field.text.is_empty() {
        return Vec::new();
    }
    std::iter::once("All".to_string()).chain(set(a).groups.iter().map(|g| g.to_string())).collect()
}
