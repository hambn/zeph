//! Marks behind the words that were looked for.

use crate::item::What;
use crate::launcher::App;
use crate::ui::kit::{Kit, TEXT};
use engine::search;
use paint::canvas::{Canvas, Color, rect};
use paint::text::{Line, Weight, style};
use std::ops::Range;

pub type Marks = Vec<Range<usize>>;

/// More of a line is never seen.
const LONGEST: usize = 1200;

/// What to mark in what is shown about the chosen row.
pub fn sought(a: &App) -> String {
    match a.list.rows.get(a.list.sel).map(|r| &r.what) {
        Some(What::File(_) | What::Clip(_)) => a.field.text.trim().to_string(),
        _ => String::new(),
    }
}

/// The marks of each line. Words may go on from one line to the next.
pub fn of(sought: &str, lines: &[String]) -> Vec<Marks> {
    if sought.is_empty() {
        return vec![Vec::new(); lines.len()];
    }
    let cut = |l: &'_ String| l.floor_char_boundary(LONGEST);
    let all = lines.iter().map(|l| &l[..cut(l)]).collect::<Vec<_>>().join("\n");
    let marks = search::marks(sought, &all);
    let mut from = 0;
    lines.iter().map(|l| {
        let (a, b) = (from, from + cut(l));
        from = b + 1;
        marks.iter().filter(|m| m.start < b && m.end > a).map(|m| m.start.max(a) - a..m.end.min(b) - a).collect()
    }).collect()
}

impl Kit {
    /// A whole line, with its middle at `y`, and marks behind some of it.
    pub fn put(&mut self, c: &mut Canvas, x: f32, y: f32, t: &str, size: f32, w: Weight, color: Color, marks: &Marks) {
        let base = y + self.fonts.cap(size, w) / 2.0;
        let mut line = self.fonts.layout(t, size, w, c.scale);
        if !marks.is_empty() {
            let mark = self.accent.mix(Color::WHITE, 0.12).fade(0.55);
            for (from, to) in spans(&line, marks) {
                let (from, to) = (from / c.scale, to / c.scale);
                c.fill_round(rect(x + from - 1.5, y - size * 0.68, to - from + 3.0, size * 1.36), 3.5, mark);
            }
            let (on, off) = line.glyphs.into_iter().partition(|g| is_in(marks, g.byte));
            line.glyphs = on;
            self.fonts.draw_line(c, &line, x, base, style(size, w, TEXT));
            line.glyphs = off;
        }
        self.fonts.draw_line(c, &line, x, base, style(size, w, color));
    }

    /// A line cut where it no longer fits. When the first mark would be out of
    /// sight, what is before it is left out.
    pub fn marked(&mut self, c: &mut Canvas, x: f32, y: f32, max: f32, t: &str, size: f32, w: Weight, color: Color, marks: &Marks) {
        let Some(first) = marks.first() else {
            self.line(c, x, y, max, t, size, w, color);
            return;
        };
        let (mut t, mut marks) = (&t[..t.floor_char_boundary(LONGEST)], marks.clone());
        let shown;
        let seen = t[first.clone()].char_indices().nth(20).map_or(first.end, |i| first.start + i.0);
        if !t[..first.start].trim().is_empty() && self.fonts.width(&t[..seen], size, w) > max - size {
            // A few words before it stay.
            let near = t[..first.start].char_indices().rev().nth(15).map_or(0, |i| i.0);
            let from = t[near..first.start].find(' ').map_or(near, |i| near + i);
            let from = from + t[from..first.start].len() - t[from..first.start].trim_start().len();
            shown = format!("…{}", &t[from..]);
            t = &shown;
            let by = |i: usize| i - from + '…'.len_utf8();
            marks = marks.iter().map(|m| by(m.start)..by(m.end)).collect();
        }
        let t = self.fonts.fit(t, size, w, max);
        self.put(c, x, y, &t, size, w, color, &marks);
    }
}

fn is_in(marks: &Marks, byte: usize) -> bool {
    marks.iter().any(|m| m.contains(&byte))
}

/// Where the marked letters stand, those side by side as one.
fn spans(line: &Line, marks: &Marks) -> Vec<(f32, f32)> {
    let ends = line.glyphs.iter().skip(1).map(|g| g.x).chain([line.width]);
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (g, end) in line.glyphs.iter().zip(ends).filter(|(g, _)| is_in(marks, g.byte)) {
        match out.last_mut() {
            Some(l) if g.x - l.1 < 1.0 => l.1 = end,
            _ => out.push((g.x, end)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_has_its_marks() {
        let lines = ["set timing".to_string(), "information.".into(), "timing".into()];
        assert_eq!(of("timing information", &lines), [vec![4..10], vec![0..11], vec![]]);
        assert_eq!(of("", &lines), [vec![], vec![], vec![]]);
        assert_eq!(of("\"version\"", &["ADD VERSION NUMBER(10);".into()]), [vec![4..11]]);
    }
}
