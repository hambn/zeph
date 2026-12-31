//! State of the interactive OCR tool.

use ml::ocr::Seen;
use paint::Picture;
use paint::canvas::{Rect, rect};
use std::rc::Rc;

#[derive(Default)]
pub struct State {
    pub doc: crate::ui::result::Document,
    pub original: bool,
    /// Original uncropped image (kept so the user can re-crop anytime).
    pub source: Option<Rc<Picture>>,
    /// Currently displayed image (either `source` or a cropped region of it).
    pub image: Option<Rc<Picture>>,
    /// Display label for the loaded item ("Screen capture", filename, "Clipboard image").
    pub label: String,
    /// Detected text lines with bounding boxes in `image` pixel coordinates.
    pub lines: Vec<Seen>,
    /// Indices into `lines` selected by the user (empty = all lines active for quick actions).
    pub selected: Vec<usize>,
    /// Full text extracted from multi-page PDF / video / document files.
    pub full_text: String,
    /// True while OCR inference is running in the background.
    pub busy: bool,
    /// Error message (e.g. missing OCR model).
    pub error: Option<String>,
    /// True while the user is cropping `source`.
    pub cropping: bool,
    /// Active drag start/end in launcher logical coordinates.
    pub drag_from: Option<(f32, f32)>,
    pub drag_to: Option<(f32, f32)>,
    /// Last rendered destination rect of the image inside `PAGE`.
    pub image_rect: Rect,
    /// Monotonic job counter so stale async OCR finishes are ignored.
    pub job: u64,
}

impl State {
    pub fn has_canvas(&self) -> bool {
        self.image.is_some() || self.source.is_some() || !self.full_text.is_empty() || !self.lines.is_empty()
    }

    pub fn display_image(&self) -> Option<&Rc<Picture>> {
        if self.cropping { self.source.as_ref().or(self.image.as_ref()) } else { self.image.as_ref().or(self.source.as_ref()) }
    }

    pub fn clear(&mut self) {
        self.doc = Default::default();
        self.original = false;
        self.source = None;
        self.image = None;
        self.label.clear();
        self.lines.clear();
        self.selected.clear();
        self.full_text.clear();
        self.busy = false;
        self.error = None;
        self.cropping = false;
        self.drag_from = None;
        self.drag_to = None;
        self.image_rect = rect(0.0, 0.0, 0.0, 0.0);
        self.job = self.job.wrapping_add(1);
    }

    pub fn select_all(&mut self) {
        if self.reading() {
            self.doc.all();
        } else {
            self.selected = (0..self.lines.len()).collect();
        }
    }

    pub fn toggle_line(&mut self, i: usize, additive: bool) {
        if i >= self.lines.len() {
            return;
        }
        if additive {
            if let Some(pos) = self.selected.iter().position(|&x| x == i) {
                self.selected.remove(pos);
            } else {
                self.selected.push(i);
                self.selected.sort_unstable();
            }
        } else if self.selected == [i] {
            self.selected.clear();
        } else {
            self.selected = vec![i];
        }
    }

    /// Returns the currently selected text lines joined by newlines, or all
    /// detected lines / extracted file text when nothing is specifically selected.
    pub fn reading(&self) -> bool {
        !self.cropping && !self.original && !self.doc.active().is_empty()
    }
    pub fn update_document(&mut self) {
        self.original = false;
        self.doc = Default::default();
        let text = if self.full_text.trim().is_empty() { self.active_text() } else { self.full_text.clone() };
        self.doc.set(text);
    }
    pub fn active_text(&self) -> String {
        if self.reading() {
            return self.doc.active().to_owned();
        }
        if !self.selected.is_empty() {
            let mut idx = self.selected.clone();
            idx.sort_unstable();
            idx.dedup();
            return idx
                .into_iter()
                .filter_map(|i| self.lines.get(i))
                .map(|s| s.text.trim())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }
        if !self.lines.is_empty() {
            return self.lines.iter().map(|s| s.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        }
        self.full_text.trim().to_string()
    }
}

/// Crop a `Picture` to pixel bounds `[x0..x1, y0..y1]`.
pub fn crop_picture(p: &Picture, x0: usize, y0: usize, x1: usize, y1: usize) -> Option<Picture> {
    let x0 = x0.min(p.w);
    let y0 = y0.min(p.h);
    let x1 = x1.min(p.w);
    let y1 = y1.min(p.h);
    if x1 <= x0 + 4 || y1 <= y0 + 4 {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let mut px = Vec::with_capacity(w * h);
    for y in y0..y1 {
        px.extend_from_slice(&p.px[y * p.w + x0..y * p.w + x1]);
    }
    Some(Picture { w, h, px })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ml::ocr::Line;

    fn seen(text: &str) -> Seen {
        Seen { line: Line { middle: (50.0, 10.0), way: (1.0, 0.0), long: 80.0, high: 16.0 }, text: text.into(), sure: 0.99 }
    }

    #[test]
    fn selection_and_active_text() {
        let mut s = State::default();
        s.lines = vec![seen("Hello"), seen("world"), seen("2026")];
        assert_eq!(s.active_text(), "Hello\nworld\n2026");
        s.toggle_line(1, false);
        assert_eq!(s.active_text(), "world");
        s.toggle_line(2, true);
        assert_eq!(s.active_text(), "world\n2026");
        s.toggle_line(1, true);
        assert_eq!(s.active_text(), "2026");
        s.select_all();
        assert_eq!(s.selected, [0, 1, 2]);
    }

    #[test]
    fn crops_picture_pixels() {
        let p = Picture { w: 20, h: 20, px: (0..400).collect() };
        let c = crop_picture(&p, 5, 6, 15, 16).unwrap();
        assert_eq!((c.w, c.h), (10, 10));
        assert_eq!(c.px[0], 6 * 20 + 5);
        assert!(crop_picture(&p, 5, 5, 7, 7).is_none());
    }
}

#[cfg(test)]
#[test]
fn text_without_a_preview_is_a_full_document() {
    let mut state = State::default();
    state.full_text = (1..=100).map(|i| format!("Line {i}\n")).collect();
    state.update_document();
    assert!(state.has_canvas() && state.reading());
    state.select_all();
    assert!(state.active_text().contains("Line 100"));
    state.clear();
    assert!(!state.has_canvas());
}
