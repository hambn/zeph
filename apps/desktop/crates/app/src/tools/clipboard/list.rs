use crate::item::{Icon, What};
use crate::launcher::{App, filters};
use crate::launcher::rows::{List, folder_icons, row};
use crate::ui::glyphs::Glyph;
use engine::{mime, time};
use engine::clips::Kind;
use engine::colors::Shade;
use paint::canvas::Color;

pub const CLIP_TABS: [&str; 6] = ["All", "Text", "Links", "Images", "Colours", "Files"];

/// The first line with something on it.
pub fn first_line(t: &str) -> String {
    t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(160).collect()
}

/// Check whether OCR text matches the search query (exact substring or alike-normalized).
fn ocr_matches(ocr: &str, q: &str) -> bool {
    if ocr.is_empty() {
        return false;
    }
    if ocr.to_lowercase().contains(q) {
        return true;
    }
    let q_alike = engine::alike::alike(q);
    !q_alike.is_empty() && engine::alike::alike(ocr).contains(&q_alike)
}

pub fn clips(a: &App, q: &str) -> List {
    let (q, today) = (q.to_lowercase(), time::Local::now().date.days());
    let want = [None, Some(Kind::Text), Some(Kind::Link), Some(Kind::Image), Some(Kind::Color), Some(Kind::Files)][a.tab.min(5)];
    let since = filters::days(a).map(|d| today - d as i64);
    let fits = |c: &&engine::clips::Clip| {
        since.is_none_or(|s| time::Local::at(&a.world.zone, c.time as i64).date.days() > s)
            && want.is_none_or(|k| k == c.kind)
            && (q.is_empty()
                || match c.kind {
                    Kind::Image => "image picture".contains(&q) || ocr_matches(&c.ocr, &q),
                    Kind::Files => c.text.to_lowercase().contains(&q) || ocr_matches(&c.ocr, &q),
                    _ => c.text.to_lowercase().contains(&q),
                })
    };
    let (mut rows, mut heads): List = Default::default();
    for pinned in [true, false] {
        for c in a.tools.clipboard.clips.list.iter().filter(|c| c.pinned == pinned).filter(fits) {
            let at = time::Local::at(&a.world.zone, c.time as i64);
            let head = match today - at.date.days() {
                _ if pinned => "Pinned".to_string(),
                0 => "Today".into(),
                1 => "Yesterday".into(),
                2..=6 => at.date.weekday().into(),
                _ => at.date.long(),
            };
            if heads.last().is_none_or(|h| h.1 != head) {
                heads.push((rows.len(), head));
            }
            let id = format!("clip:{}", c.id);
            let mut r = match c.kind {
                Kind::Image => row(id, Icon::File(a.tools.clipboard.clips.path(c).to_string_lossy().into_owned(), vec!["image-x-generic".into()]), "Image", first_line(&c.ocr), What::Clip(c.id)),
                Kind::Color => {
                    let k = Shade::read(&c.text).map_or(0, |s| s.code());
                    row(id, Icon::Swatch(Color::rgb(k)), c.text.trim(), "", What::Clip(c.id))
                }
                Kind::Files => {
                    let f: Vec<&str> = c.text.lines().collect();
                    let name = f[0].trim_end_matches('/').rsplit('/').next().unwrap_or(f[0]);
                    let icon = if engine::files::Item::at(f[0]).is_some_and(|i| i.dir) { folder_icons(f[0]) } else { mime::icons_of(f[0]) };
                    row(id, Icon::Theme(icon), if f.len() > 1 { format!("{name} and {} more", f.len() - 1) } else { name.into() }, first_line(&c.ocr), What::Clip(c.id))
                }
                Kind::Link => row(id, Icon::Line(Glyph::Link, Color::rgb(0x60a5fa)), c.text.trim().trim_start_matches("https://").trim_start_matches("http://"), "", What::Clip(c.id)),
                Kind::Text => row(id, Icon::Line(Glyph::Text, Color::rgb(0xaab2bf)), first_line(&c.text), "", What::Clip(c.id)),
            };
            r.side = if today - at.date.days() < 7 { at.clock() } else { String::new() };
            rows.push(r);
        }
    }
    (rows, heads)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_search_matches_exact_and_alike() {
        assert!(ocr_matches("Invoice #1042 Total $99", "invoice"));
        assert!(ocr_matches("Invoice #l042", "1042"));
        assert!(!ocr_matches("", "invoice"));
    }
}
