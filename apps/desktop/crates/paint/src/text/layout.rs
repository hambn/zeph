//! Where each letter of a line stands.

use super::{Fonts, Line, Placed, Weight, arabic};

impl Fonts {
    pub fn layout(&mut self, text: &str, size: f32, weight: Weight, scale: f32) -> Line {
        let px = size * self.grow * scale;
        let mut line = Line::default();
        let shaped;
        let mut bytes = None;
        let text = if text.chars().any(arabic::is_rtl) {
            let (s, b) = arabic::shape(text);
            shaped = s;
            bytes = Some(b);
            &shaped[..]
        } else {
            text
        };
        let mut x = 0.0;
        let mut last: Option<(u8, u16)> = None;
        let mut chars = text.char_indices().peekable();
        let mut n = 0;
        while let Some((at, c)) = chars.next() {
            let byte = bytes.as_ref().map_or(at, |b: &Vec<usize>| b.get(n).copied().unwrap_or(at));
            n += 1;
            if is_emoji(c, chars.peek().map(|p| p.1))
                && let Some(f) = self.emoji_face() {
                    let mut seq = vec![c];
                    while let Some(&(_, d)) = chars.peek() {
                        let joined = seq.last() == Some(&'\u{200d}');
                        let flag = |c: char| ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
                        if joined || matches!(d, '\u{fe0f}' | '\u{200d}' | '\u{20e3}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}') || (flag(d) && flag(c) && seq.len() == 1) {
                            seq.push(d);
                            chars.next();
                            n += 1;
                        } else {
                            break;
                        }
                    }
                    let font = &self.faces[f as usize];
                    let ids: Vec<u16> = seq.iter().filter(|c| **c != '\u{fe0f}').map(|c| font.glyph(*c)).filter(|g| *g != 0).collect();
                    // What does not belong together is shown by its first part, but
                    // a flag that the font lacks by both of its letters.
                    let flag = ('\u{1f1e6}'..='\u{1f1ff}').contains(&c);
                    let glyphs = if flag || font.joins(&ids) { font.join(&ids) } else { vec![ids.first().copied().unwrap_or(0)] };
                    let (starts, width) = font.side_by_side(&glyphs, px);
                    line.glyphs.extend(glyphs.iter().zip(starts).map(|(g, at)| Placed { face: f, glyph: *g, x: x + at, byte }));
                    x += width;
                    last = None;
                    continue;
                }
            if matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}') {
                continue;
            }
            let c = if c.is_control() { ' ' } else { c };
            let f = self.face_for(weight, c);
            let font = &self.faces[f as usize];
            let g = font.glyph(c);
            let k = px / font.units;
            if let Some((lf, lg)) = last
                && lf == f {
                    x += font.kerning(lg, g) * k;
                }
            line.glyphs.push(Placed { face: f, glyph: g, x, byte });
            x += font.advance(g) * k;
            last = Some((f, g));
        }
        line.width = x;
        line
    }

    /// Width in logical pixels.
    pub fn width(&mut self, text: &str, size: f32, weight: Weight) -> f32 {
        self.layout(text, size, weight, 1.0).width
    }

    /// The start of `text` that fits in `max` logical pixels, with an ellipsis
    /// when something was left out.
    pub fn fit(&mut self, text: &str, size: f32, weight: Weight, max: f32) -> String {
        let text = text.split(['\n', '\r']).next().unwrap_or("");
        // Nothing past this could be visible, so do not measure it.
        let end = text.char_indices().nth((max / size * 6.0) as usize + 8).map_or(text.len(), |c| c.0);
        let head = &text[..end];
        let line = self.layout(head, size, weight, 1.0);
        if line.width <= max && end == text.len() {
            return head.to_string();
        }
        let room = max - self.width("…", size, weight);
        let cut = reaches(&line, room).unwrap_or(head.len());
        format!("{}…", head.get(..cut).unwrap_or("").trim_end())
    }

    /// Break into lines no wider than `max`; the last one gets the ellipsis.
    pub fn wrap(&mut self, text: &str, size: f32, weight: Weight, max: f32, lines: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for para in text.split('\n') {
            let mut rest = para.trim_end_matches('\r');
            loop {
                if out.len() + 1 == lines {
                    let tail = if rest.len() < para.len() || rest.len() < 2000 { rest } else { &rest[..rest.floor_char_boundary(2000)] };
                    out.push(self.fit(tail, size, weight, max));
                    return out;
                }
                let end = rest.char_indices().nth((max / size * 6.0) as usize + 8).map_or(rest.len(), |c| c.0);
                let line = self.layout(&rest[..end], size, weight, 1.0);
                if line.width <= max && end == rest.len() {
                    out.push(rest.to_string());
                    break;
                }
                let hard = reaches(&line, max).unwrap_or(end).max(rest.chars().next().map_or(1, |c| c.len_utf8()));
                let hard = rest.floor_char_boundary(hard);
                let soft = rest[..hard].rfind(' ').filter(|i| *i > 0);
                let cut = soft.unwrap_or(hard).max(1);
                out.push(rest[..cut].trim_end().to_string());
                rest = rest[cut..].trim_start();
                if rest.is_empty() {
                    break;
                }
            }
        }
        out
    }
}

/// The byte of the first letter that no longer fits in `room`, in the order
/// of reading: from right to left, that is not the order they stand in.
fn reaches(line: &Line, room: f32) -> Option<usize> {
    let ends = line.glyphs.iter().skip(1).map(|g| g.x).chain([line.width]);
    let mut wide: Vec<(usize, f32)> = line.glyphs.iter().zip(ends).map(|(g, end)| (g.byte, end - g.x)).collect();
    wide.sort_by_key(|w| w.0);
    let mut x = 0.0;
    wide.into_iter().find(|w| {
        x += w.1;
        x > room + 0.01
    }).map(|w| w.0)
}

fn is_emoji(c: char, next: Option<char>) -> bool {
    let n = c as u32;
    if matches!(n, 0x1f000..=0x1faff) {
        return true;
    }
    if next == Some('\u{fe0f}') || (next == Some('\u{20e3}')) {
        return true;
    }
    matches!(n, 0x231a | 0x231b | 0x23e9..=0x23ec | 0x23f0 | 0x23f3 | 0x25fd | 0x25fe | 0x2614 | 0x2615 | 0x2648..=0x2653
        | 0x267f | 0x2693 | 0x26a1 | 0x26aa | 0x26ab | 0x26bd | 0x26be | 0x26c4 | 0x26c5 | 0x26ce | 0x26d4 | 0x26ea | 0x26f2
        | 0x26f3 | 0x26f5 | 0x26fa | 0x26fd | 0x2705 | 0x270a | 0x270b | 0x2728 | 0x274c | 0x274e | 0x2753..=0x2755 | 0x2757
        | 0x2795..=0x2797 | 0x27b0 | 0x27bf | 0x2b1b | 0x2b1c | 0x2b50 | 0x2b55)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_in_the_order_of_reading() {
        let line = |bytes: &[usize]| Line { width: bytes.len() as f32 * 10.0, glyphs: bytes.iter().enumerate().map(|(i, b)| Placed { face: 0, glyph: 1, x: i as f32 * 10.0, byte: *b }).collect() };
        assert_eq!(reaches(&line(&[0, 1, 2, 3]), 25.0), Some(2));
        assert_eq!(reaches(&line(&[6, 4, 2, 0]), 25.0), Some(4));
        assert_eq!(reaches(&line(&[6, 4, 2, 0]), 40.0), None);
    }
}
