use super::acts::ClipAct;
use crate::item::{Act, Art, Details, Mode, action};
use crate::launcher::App;
use crate::tools::ocr::acts::OcrAct;
use crate::ui::glyphs::Glyph;
use crate::ui::pics;
use engine::{dirs, files, time};
use engine::clips::Kind;
use engine::colors::Shade;
use host::Clip;

/// Something copied before.
pub fn details(a: &mut App, id: u64, d: &mut Details) {
    let Some(c) = a.tools.clipboard.clips.get(id).cloned() else { return };
    let mut copy = "Copy";
    match c.kind {
        Kind::Text => {
            let t = a.tools.clipboard.clips.full(&c);
            d.art = Art::Text(t.clone(), false);
            d.title = String::new();
            d.facts.push(("Characters".into(), t.chars().count().to_string()));
            d.facts.push(("Words".into(), t.split_whitespace().count().to_string()));
            if t.trim().lines().count() > 1 {
                d.facts.push(("Lines".into(), t.trim().lines().count().to_string()));
            }
        }
        Kind::Link => {
            let u = c.text.trim().to_string();
            d.title = u.split("//").nth(1).unwrap_or(&u).split('/').next().unwrap_or("").trim_start_matches("www.").into();
            d.about = u.clone();
            d.acts.push(action(Glyph::Open, "Open in browser", "Ctrl+Enter", Act::Url(u)));
        }
        Kind::Image => {
            let p = a.tools.clipboard.clips.path(&c).to_string_lossy().into_owned();
            d.title = String::new();
            d.art = Art::Photo(p.clone());
            copy = "Copy picture";
            d.facts.push(("Size".into(), files::size(c.size as u64)));
            if !c.ocr.is_empty() {
                let snippet: String = c.ocr.replace('\n', " ").chars().take(120).collect();
                d.facts.push(("Text (OCR)".into(), snippet));
                d.acts.push(action(Glyph::Text, "Copy text (OCR)", "", Act::Copy(Clip::Text(c.ocr.clone()))));
            }
            if crate::models::ocr_enabled(&a.world.set) {
                d.acts.push(action(Glyph::Scan, "Open in OCR", "", Act::Ocr(OcrAct::File(p.clone()))));
            }
            d.acts.push(action(Glyph::Maximize, "Look closer", "Shift+Enter", Act::Look(p.clone())));
            d.acts.push(action(Glyph::Open, "Open", "Ctrl+Enter", Act::Open(vec![p])));
        }
        Kind::Color => {
            if let Some(s) = Shade::read(&c.text) {
                d.art = Art::Color(s.code());
                d.title = String::new();
                d.acts.push(action(Glyph::Palette, "Open in Colours", "Ctrl+Enter", Act::Type(Mode::Colors, s.to_hex())));
            }
        }
        Kind::Files => {
            let v: Vec<String> = c.text.lines().map(String::from).collect();
            copy = if v.len() > 1 { "Copy files" } else { "Copy file" };
            if v.len() == 1 && pics::has_photo(&v[0]) {
                d.art = Art::Photo(v[0].clone());
                d.acts.push(action(Glyph::Maximize, "Look closer", "Shift+Enter", Act::Look(v[0].clone())));
            }
            d.about = v.iter().take(4).map(|p| dirs::short(p)).collect::<Vec<_>>().join("  ");
            if !c.ocr.is_empty() {
                let snippet: String = c.ocr.replace('\n', " ").chars().take(120).collect();
                d.facts.push(("Text (OCR)".into(), snippet));
                d.acts.push(action(Glyph::Text, "Copy text (OCR)", "", Act::Copy(Clip::Text(c.ocr.clone()))));
            }
            if crate::models::ocr_enabled(&a.world.set)
                && let Some(first) = v.first()
            {
                d.acts.push(action(Glyph::Scan, "Open in OCR", "", Act::Ocr(OcrAct::File(first.clone()))));
            }
            d.acts.push(action(Glyph::Open, "Open", "Ctrl+Enter", Act::Open(v.clone())));
            d.acts.push(action(Glyph::Folder, "Show in folder", "", Act::Reveal(v.clone())));
        }
    }
    d.facts.push(("Copied".into(), time::ago(c.time, &a.world.zone)));
    d.acts.insert(0, action(Glyph::Copy, copy, "Enter", Act::Clip(ClipAct::Copy(id))));
    if matches!(c.kind, Kind::Text | Kind::Link) && a.world.has(Mode::Library) {
        let t = a.tools.clipboard.clips.full(&c);
        d.acts.push(action(Glyph::Star, "Keep in Library", "Ctrl+Shift+L", Act::Name(t)));
    }
    let pin = if c.pinned { "Unpin" } else { "Pin to the top" };
    d.acts.push(action(Glyph::Pin, pin, "Ctrl+Shift+P", Act::Clip(ClipAct::Pin(id))));
    d.acts.push(action(Glyph::Trash, "Delete", "Ctrl+Delete", Act::Clip(ClipAct::Delete(id))));
    d.acts.push(action(Glyph::Trash, "Delete all but the pinned", "Ctrl+Shift+Delete", Act::Confirm { ask: "Delete everything copied, except what is pinned?".into(), yes: "Delete", act: Box::new(Act::Clip(ClipAct::Clear)) }));
}
