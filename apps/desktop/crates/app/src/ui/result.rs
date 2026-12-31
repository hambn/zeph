//! Shared document and action strip for recognition tools. Selection is a range
//! in the original UTF-8 text, not a reconstruction from painted words.
use super::{
    glyphs::Glyph,
    kit::{HOVER, Kit, MUTED, TEXT},
};
use crate::{
    item::{Act, action},
    launcher::{App, Hit},
};
use paint::{
    canvas::{Canvas, Rect, rect},
    text::Weight,
};
use std::ops::Range;

const STEP: f32 = 23.;
#[derive(Default)]
pub struct Document {
    text: String,
    lines: Vec<Range<usize>>,
    points: Vec<(f32, f32, usize)>,
    pub selection: Range<usize>,
    width: f32,
    offset: f32,
    limit: f32,
    reflow: Option<usize>,
}
impl Document {
    pub fn set(&mut self, text: String) {
        if self.text == text {
            return;
        }
        if self.selection.end > text.len() || !text.starts_with(&self.text[..self.selection.end]) {
            self.selection = 0..0;
        }
        // Partial speech updates normally touch only the last line. Keep the
        // stable prefix laid out rather than reshaping a whole long recording.
        let common = self.text.bytes().zip(text.bytes()).take_while(|(a, b)| a == b).count();
        let keep = self.lines.partition_point(|line| line.end < common).saturating_sub(1);
        let from = self.lines.get(keep).map_or(0, |l| l.start);
        self.lines.truncate(keep);
        self.reflow = Some(from);
        self.text = text;
        self.points.clear();
    }
    pub fn bytes(&self) -> usize {
        self.text.capacity()
            + self.lines.capacity() * std::mem::size_of::<Range<usize>>()
            + self.points.capacity() * std::mem::size_of::<(f32, f32, usize)>()
    }
    pub fn active(&self) -> &str {
        if self.selection.is_empty() { &self.text } else { &self.text[self.selection.clone()] }
    }
    pub fn all(&mut self) {
        self.selection = 0..self.text.len();
    }
    pub fn scroll(&mut self, dy: f32) {
        self.offset = (self.offset - dy * 32.).clamp(0., self.limit);
    }
    pub fn select(&mut self, from: (f32, f32), to: (f32, f32)) {
        let near = |(x, y): (f32, f32)| {
            self.points
                .iter()
                .min_by(|a, b| {
                    let dist = |p: &(f32, f32, usize)| ((p.1 - y).abs(), (p.0 - x).abs());
                    dist(a).partial_cmp(&dist(b)).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map_or(0, |p| p.2)
        };
        let (a, b) = (near(from), near(to));
        self.selection = a.min(b)..a.max(b);
    }
    pub fn draw(&mut self, kit: &mut Kit, c: &mut Canvas, r: Rect, follow: bool) {
        let view = r.inset(16.);
        if self.width != view.w {
            self.width = view.w;
            self.lines.clear();
            self.reflow = Some(0);
        }
        if let Some(mut pos) = self.reflow.take() {
            for line in kit.fonts.wrap(&self.text[pos..], 14., Weight::Regular, view.w, usize::MAX) {
                let Some(skip) = self.text[pos..].find(&line) else { continue };
                pos += skip;
                self.lines.push(pos..pos + line.len());
                pos += line.len();
            }
        }
        let bottom = self.offset >= self.limit - 1.;
        self.limit = (self.lines.len() as f32 * STEP - view.h).max(0.);
        self.offset = if follow && bottom && self.selection.is_empty() { self.limit } else { self.offset.min(self.limit) };
        self.points.clear();
        c.clipped(view, |c| {
            for (i, range) in self.lines.iter().enumerate().skip((self.offset / STEP) as usize) {
                let y = view.y + STEP * i as f32 - self.offset;
                if y >= view.bottom() {
                    break;
                }
                let text = &self.text[range.clone()];
                let line = kit.fonts.layout(text, 14., Weight::Regular, 1.);
                for (n, g) in line.glyphs.iter().enumerate() {
                    let x = view.x + g.x;
                    let end = line.glyphs.get(n + 1).map_or(line.width, |g| g.x);
                    let byte = range.start + g.byte;
                    if self.selection.contains(&byte) {
                        c.fill_rect(rect(x, y, end - g.x, STEP), kit.accent.fade(0.42));
                    }
                    if self.text.is_char_boundary(byte) {
                        self.points.push((x, y + STEP / 2., byte));
                    }
                }
                self.points.push((view.x + line.width, y + STEP / 2., range.end));
                kit.line(c, view.x, y + STEP / 2., view.w, text, 14., Weight::Regular, TEXT);
            }
        });
        if self.limit > 0. {
            let h = (view.h * view.h / (view.h + self.limit)).max(16.);
            c.fill_round(rect(r.right() - 7., view.y + (view.h - h) * self.offset / self.limit, 3., h), 1.5, MUTED.fade(0.5));
        }
    }
}

pub fn button(a: &mut App, c: &mut Canvas, r: Rect, g: Glyph, label: &str, act: Act, primary: bool) {
    let over = a.pointer.at.is_some_and(|p| r.contains(p.0, p.1));
    c.fill_round(r, 8., if primary { a.kit.accent.fade(if over { 0.52 } else { 0.34 }) } else { HOVER.fade(if over { 1. } else { 0.45 }) });
    a.kit.glyphs.draw(c, g, r.x + 10., r.y + r.h / 2. - 7., 14., TEXT);
    a.kit.line(c, r.x + 30., r.y + r.h / 2., r.w - 37., label, 13., Weight::Medium, TEXT);
    a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
    a.pointer.doings.push(act);
}

pub fn actions(a: &mut App, c: &mut Canvas, r: Rect, items: Vec<(Glyph, &str, Act)>) {
    let mut x = r.x;
    let mut more = Vec::new();
    for (i, (g, name, act)) in items.into_iter().enumerate() {
        let w = a.kit.fonts.width(name, 13., Weight::Medium) + 44.;
        if i >= 2 || !more.is_empty() || x + w + 100. > r.right() {
            more.push(action(g, name, "", act));
            continue;
        }
        button(a, c, rect(x, r.y, w, 32.), g, name, act, i == 0);
        x += w + 8.;
    }
    if !more.is_empty() {
        button(a, c, rect(r.right() - 88., r.y, 88., 32.), Glyph::Down, "More", Act::Menu(more), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversed_range_preserves_spaces_and_unicode() {
        let mut d = Document::default();
        d.set("a فارسی\n  b".into());
        d.points = vec![(0., 0., 2), (10., 23., d.text.len())];
        d.select((10., 23.), (0., 0.));
        assert_eq!(d.active(), "فارسی\n  b");
        d.set("new".into());
        assert_eq!(d.active(), "new");
    }
}
