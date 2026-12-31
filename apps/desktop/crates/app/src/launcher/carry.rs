//! Files dragged from the launcher to another program.

use super::{App, Hit};
use crate::item::{Icon, What};
use crate::launcher::rows;
use engine::clips::Kind;
use engine::files::Item;
use host::{Host, Sticker};
use paint::canvas::{Canvas, Color, rect};
use paint::text::Weight;

/// How far the pointer goes, held down, until it is no longer a click.
const FAR: f32 = 6.0;
/// How large the picture beside the pointer is.
const WIDE: f32 = 92.0;

/// The button is held on something that can be dragged: what it does as a
/// click waits until it is let go.
pub struct Held {
    from: (f32, f32),
    hit: Hit,
    files: Vec<String>,
    twice: bool,
}

impl App {
    /// The files that go along when this is dragged.
    fn carried(&self, h: &Hit) -> Vec<Item> {
        match h {
            Hit::Row(i) => match self.list.rows.get(*i).map(|r| &r.what) {
                Some(What::File(f)) if self.picks.has(&f.path) => self.picks.items.clone(),
                Some(What::File(f)) => vec![f.clone()],
                Some(What::Clip(id)) => {
                    let clips = &self.tools.clipboard.clips;
                    match clips.get(*id) {
                        Some(c) if c.kind == Kind::Image => vec![Item::new(clips.path(c).to_string_lossy().into_owned(), false)],
                        Some(c) if c.kind == Kind::Files => c.text.lines().map(|l| Item::new(l.to_string(), false)).collect(),
                        _ => Vec::new(),
                    }
                }
                _ => Vec::new(),
            },
            Hit::Photo => self.viewed().map(|p| Item::new(p, false)).into_iter().collect(),
            Hit::Inside(i) => match &self.browser {
                Some(b) if b.picked.contains(i) => b.picked.iter().filter_map(|k| b.items.get(*k).cloned()).collect(),
                Some(b) => b.items.get(*i).cloned().into_iter().collect(),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Whether what this press does has to wait, as it may begin a drag.
    pub(super) fn holds(&mut self, h: &Hit, twice: bool) -> bool {
        let files = paths(self.carried(h));
        if files.is_empty() {
            return false;
        }
        if let Hit::Row(i) = h {
            self.select(*i);
        }
        self.pointer.held = Some(Held { from: self.pointer.at.unwrap_or_default(), hit: h.clone(), files, twice });
        true
    }

    pub(super) fn release(&mut self, host: &mut dyn Host) {
        let was = self.pointer.pressed.take();
        self.dirty = true;
        if was == Some(Hit::OcrCanvas) {
            crate::tools::ocr::canvas::released(self);
            return;
        }
        if was == Some(Hit::SttStage) {
            crate::tools::stt::canvas::released(self);
            return;
        }
        if let Some(twice) = self.let_viewer_go() {
            return self.click(Hit::Photo, twice, host);
        }
        let Some(held) = self.pointer.held.take() else { return };
        // The list may have changed under the pointer since.
        if self.pointer.hit().as_ref() == Some(&held.hit) && paths(self.carried(&held.hit)) == held.files {
            self.click(held.hit, held.twice, host);
        }
    }

    /// The pointer moved with the button down. Says whether that is all there
    /// is to it.
    pub(super) fn carries(&mut self, x: f32, y: f32, host: &mut dyn Host) -> bool {
        let Some(held) = &self.pointer.held else { return self.pointer.dragging };
        if (x - held.from.0).hypot(y - held.from.1) < FAR {
            return true;
        }
        let Some(held) = self.pointer.held.take() else { return true };
        self.pointer.pressed = None;
        let mut items = self.carried(&held.hit);
        // What was pressed is what goes, whatever is there by now.
        if paths(items.clone()) != held.files {
            items = held.files.iter().map(|p| Item::new(p.clone(), false)).collect();
        }
        let picture = self.sticker(&items);
        self.pointer.dragging = host.drag(&held.files, picture);
        self.dirty = true;
        true
    }

    /// Dropped somewhere, or nowhere.
    pub(super) fn dragged(&mut self, arrived: bool) {
        self.pointer.let_go();
        self.dirty = true;
        // As after any other thing that was done, nothing is left to resume.
        self.want_hide |= arrived;
    }

    /// The first of the files, and how many there are.
    fn sticker(&mut self, items: &[Item]) -> Sticker {
        let side = (WIDE * self.scale).ceil() as usize;
        let mut px = vec![0; side * side];
        let mut c = Canvas::new(&mut px, side, side, self.scale);
        let icons: Vec<Icon> = items.iter().take(3).map(|i| rows::file_row(i.clone()).icon).collect();
        // Below the pointer and to its right, so that both are seen.
        let r = rect(23.0, 16.0, 46.0, 46.0);
        self.kit.pics.sooner(&icons, [r.w, r.w * crate::ui::kit::BEHIND].map(|w| (w * self.scale).round() as usize));
        // Thin icons would be lost on whatever is below.
        let wide = if icons.len() > 1 { 22.0 } else { 8.0 };
        let plate = rect(r.x - wide, r.y - 8.0, r.w + 2.0 * wide, r.h + 16.0);
        c.fill_round(plate, 13.0, Color(0xd81e242d));
        c.stroke_round(plate, 13.0, 1.0, Color(0x30ffffff));
        self.kit.fan(&mut c, &icons, r);
        if items.len() > 1 {
            let n = if items.len() > 999 { "999+".into() } else { items.len().to_string() };
            let w = (self.kit.fonts.width(&n, 11.5, Weight::Bold) + 11.0).max(20.0);
            let b = rect((r.right() + 6.0 - w).max(0.0), r.bottom() - 9.0, w, 20.0);
            c.fill_round(b, 10.0, self.kit.accent);
            c.stroke_round(b, 10.0, 1.0, Color(0x50ffffff));
            self.kit.middle(&mut c, b, &n, 11.5, Weight::Bold, Color::WHITE);
        }
        Sticker { w: side, h: side, px }
    }
}

fn paths(items: Vec<Item>) -> Vec<String> {
    items.into_iter().map(|i| i.path).collect()
}
