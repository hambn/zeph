//! Something to read in the details panel: a word's meanings, a web page, a
//! page of the help. A list of blocks, wrapped once and scrolled after that.

use crate::help::demo;
use crate::item::{Act, Art, Mode};
use crate::launcher::{App, Hit};
use crate::ui::glyphs::Glyph;
use crate::ui::kit::{FAINT, HOVER, Kit, MUTED, TEXT};
use crate::ui::skin::Skin;
use crate::ui::spring::Spring;
use paint::canvas::{Canvas, Color, Rect, rect};
use paint::text::{Fonts, Weight};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SOFT: Color = Color(0xdcf4f5f7);

#[derive(Clone, Debug)]
pub enum Block {
    /// A picture's address or path. Takes no room if it cannot be had.
    Picture(String),
    /// In large type, with what its button does.
    Title(String, Option<(Glyph, Act)>),
    Note(String),
    Head(String),
    Text(String),
    /// Its number, what it says, and examples.
    Sense(usize, String, Vec<String>),
    Keys(Vec<(String, String)>),
    Chips(Vec<(Glyph, String, Act)>),
    /// A small Zeph that shows how it is done.
    Demo(Mode),
    /// Something to try, and what it shows.
    Tries(Vec<(String, String, Act)>),
}

enum Piece {
    Line { x: f32, y: f32, text: String, size: f32, weight: Weight, color: Color },
    Plate(Rect, Color),
    Chip(Rect, Glyph, String, Act),
    Button(Rect, Glyph, Act),
    /// A row that can be clicked, drawn below its text.
    Press(Rect, Act),
    Picture(f32),
    Demo(f32, Mode),
}

pub struct Reader {
    /// The row it belongs to.
    id: String,
    doc: Option<Rc<Vec<Block>>>,
    pieces: Vec<Piece>,
    total: f32,
    view: Rect,
    /// How tall the picture is: unknown, or none.
    tall: Option<f32>,
    pub scroll: Spring,
    /// When the demo began, and when it looks different next.
    began: Option<Instant>,
    pub due: Option<Instant>,
}

impl Default for Reader {
    fn default() -> Reader {
        Reader { id: String::new(), doc: None, pieces: Vec::new(), total: 0.0, view: rect(0.0, 0.0, 0.0, 0.0), tall: None, scroll: Spring::new(0.0, 26.0), began: None, due: None }
    }
}

impl Reader {
    pub fn by(&mut self, dy: f32, smooth: bool) {
        self.scroll.to = (self.scroll.to + dy).clamp(0.0, (self.total - self.view.h).max(0.0));
        if smooth {
            self.scroll.jump(self.scroll.to);
        }
    }

    /// How tall the part it is read in is.
    pub fn high(&self) -> f32 {
        self.view.h
    }

    /// Most of what is seen at once.
    pub fn page(&self) -> f32 {
        self.view.h * 0.85
    }

    pub fn total(&self) -> f32 {
        self.total
    }

    pub fn forget(&mut self) {
        *self = Reader::default();
    }
}

const PICTURE: f32 = 150.0;

/// The blocks as lines of a width, one below the other.
struct Lay<'a> {
    fonts: &'a mut Fonts,
    w: f32,
    y: f32,
    out: Vec<Piece>,
}

impl Lay<'_> {
    fn text(&mut self, x: f32, t: &str, size: f32, weight: Weight, color: Color, end: f32) {
        let step = (size * 1.48).round();
        for l in t.lines() {
            for l in self.fonts.wrap(l, size, weight, self.w - x - end, 60) {
                self.out.push(Piece::Line { x, y: self.y + step / 2.0, text: l, size, weight, color });
                self.y += step;
            }
        }
    }

    fn block(&mut self, b: &Block, accent: Color, tall: Option<f32>) {
        match b {
            Block::Picture(_) => {
                let h = tall.unwrap_or(PICTURE);
                self.out.push(Piece::Picture(self.y));
                self.y += if h > 0.0 { h + 14.0 } else { 0.0 };
            }
            Block::Demo(m) => {
                self.out.push(Piece::Demo(self.y + 6.0, *m));
                self.y += demo::TALL + 20.0;
            }
            Block::Title(t, button) => {
                let from = self.y;
                let size = if t.chars().count() > 34 { 18.0 } else { 23.0 };
                self.text(0.0, t, size, Weight::Bold, TEXT, if button.is_some() { 44.0 } else { 0.0 });
                if let Some((g, act)) = button {
                    self.out.push(Piece::Button(rect(self.w - 34.0, from, 34.0, 34.0), *g, act.clone()));
                }
            }
            Block::Note(t) => {
                self.text(0.0, t, 13.0, Weight::Regular, MUTED, 0.0);
                self.y += 5.0;
            }
            Block::Head(t) => {
                self.y += 9.0;
                self.text(0.0, t, 13.0, Weight::Bold, accent, 0.0);
                self.y += 3.0;
            }
            Block::Text(t) => {
                self.text(0.0, t, 14.0, Weight::Regular, SOFT, 0.0);
                self.y += 8.0;
            }
            Block::Sense(n, t, examples) => {
                self.out.push(Piece::Line { x: 0.0, y: self.y + 10.5, text: n.to_string(), size: 12.5, weight: Weight::Medium, color: FAINT });
                self.text(22.0, t, 14.0, Weight::Regular, TEXT, 0.0);
                for e in examples {
                    let from = self.y + 3.0;
                    self.y += 2.0;
                    self.text(32.0, e, 13.0, Weight::Regular, MUTED, 0.0);
                    self.out.push(Piece::Plate(rect(23.0, from, 2.0, self.y - from - 1.0), Color(0x30ffffff)));
                }
                self.y += 7.0;
            }
            Block::Keys(list) => {
                for (k, t) in list {
                    let kw = (self.fonts.width(k, 12.5, Weight::Medium) + 16.0).max(30.0);
                    self.out.push(Piece::Plate(rect(0.0, self.y + 1.0, kw, 22.0), Color(0x18ffffff)));
                    self.out.push(Piece::Line { x: 8.0, y: self.y + 12.0, text: k.clone(), size: 12.5, weight: Weight::Medium, color: SOFT });
                    self.y += 2.0;
                    let from = self.y;
                    self.text(kw.max(92.0) + 12.0, t, 13.5, Weight::Regular, MUTED, 0.0);
                    self.y = self.y.max(from + 22.0) + 5.0;
                }
            }
            Block::Chips(list) => {
                let mut x = 0.0;
                self.y += 2.0;
                for (g, t, act) in list {
                    let cw = (self.fonts.width(t, 12.5, Weight::Medium) + 36.0).min(self.w);
                    if x > 0.0 && x + cw > self.w {
                        x = 0.0;
                        self.y += 33.0;
                    }
                    self.out.push(Piece::Chip(rect(x, self.y, cw, 28.0), *g, t.clone(), act.clone()));
                    x += cw + 6.0;
                }
                self.y += 38.0;
            }
            Block::Tries(list) => {
                for (t, n, act) in list {
                    let r = rect(-8.0, self.y, self.w + 16.0, 30.0);
                    self.out.push(Piece::Press(r, act.clone()));
                    let nw = self.fonts.width(n, 12.5, Weight::Regular).min(self.w * 0.5);
                    let t = self.fonts.fit(t, 13.5, Weight::Medium, self.w - nw - 14.0);
                    self.out.push(Piece::Line { x: 0.0, y: self.y + 15.0, text: t, size: 13.5, weight: Weight::Medium, color: TEXT });
                    let n = self.fonts.fit(n, 12.5, Weight::Regular, self.w * 0.5);
                    self.out.push(Piece::Line { x: self.w - self.fonts.width(&n, 12.5, Weight::Regular), y: self.y + 15.0, text: n, size: 12.5, weight: Weight::Regular, color: FAINT });
                    self.y += 31.0;
                }
                self.y += 4.0;
            }
        }
    }
}

/// Draw what is to be read into `r`, scrolled as far as it is.
pub fn draw(a: &mut App, c: &mut Canvas, doc: &Rc<Vec<Block>>, r: Rect) {
    let id = a.list.rows.get(a.list.sel).map(|r| r.id.clone()).unwrap_or_default();
    let skin = a.skin.clone();
    for (r, act) in paint(&mut a.kit, &skin, a.animate, &mut a.reader, c, &id, doc, r, a.pointer.at) {
        a.pointer.hits.push((r, Hit::Do(a.pointer.doings.len())));
        a.pointer.doings.push(act);
    }
    if a.reader.scroll.moving() {
        a.list.bar_until = Some(Instant::now() + Duration::from_millis(900));
    }
}

/// The same for whoever has something to read; gives what can be clicked.
#[allow(clippy::too_many_arguments)]
pub fn paint(kit: &mut Kit, skin: &Skin, moves: bool, reader: &mut Reader, c: &mut Canvas, id: &str, doc: &Rc<Vec<Block>>, r: Rect, mouse: Option<(f32, f32)>) -> Vec<(Rect, Act)> {
    let mut press = Vec::new();
    if reader.id != id {
        reader.forget();
        reader.id = id.to_string();
    }
    reader.due = None;
    // A picture that came, or never will, changes where the rest goes.
    let picture = doc.iter().find_map(|b| if let Block::Picture(p) = b { Some(p.clone()) } else { None });
    let shot = picture.map(|p| kit.pics.photo(&mut kit.work, &p, (r.w * c.scale) as usize, (PICTURE * c.scale) as usize));
    let tall = match &shot {
        Some((Some(p), _)) => Some(p.h as f32 / c.scale),
        Some((None, true)) => Some(0.0),
        _ => None,
    };
    if reader.doc.as_ref().is_none_or(|d| !Rc::ptr_eq(d, doc)) || reader.view.w != r.w || reader.tall != tall {
        let accent = kit.accent.mix(Color::WHITE, 0.45);
        let mut l = Lay { fonts: &mut kit.fonts, w: r.w, y: 2.0, out: Vec::new() };
        doc.iter().for_each(|b| l.block(b, accent, tall));
        (reader.pieces, reader.total) = (l.out, l.y + 10.0);
        (reader.doc, reader.tall) = (Some(doc.clone()), tall);
    }
    reader.view = r;
    let most = (reader.total - r.h).max(0.0);
    if reader.scroll.to > most {
        reader.scroll.jump(most);
    }
    let at = reader.scroll.at;
    let pieces = std::mem::take(&mut reader.pieces);
    // Rows reach a little past the text.
    let v = rect(r.x - 8.0, r.y, r.w + 16.0, r.h);
    let mouse = mouse.filter(|m| v.contains(m.0, m.1));
    let over = |b: Rect| mouse.is_some_and(|m| b.contains(m.0, m.1));
    c.scrolled(v, at.min(14.0), (most - at).clamp(0.0, 24.0), |c| {
        let seen = |y: f32, h: f32| y + h > v.y && y < v.bottom();
        for p in &pieces {
            let on = |b: &Rect| rect(r.x + b.x, r.y + b.y - at, b.w, b.h);
            match p {
                Piece::Line { x, y, text, size, weight, color } => {
                    let y = r.y + y - at;
                    if seen(y - 20.0, 40.0) {
                        kit.line(c, r.x + x, y, r.w - x + 8.0, text, *size, *weight, *color);
                    }
                }
                Piece::Plate(b, k) => {
                    let b = on(b);
                    if seen(b.y, b.h) {
                        c.fill_round(b, if b.h > 10.0 && b.w > 10.0 { 6.0 } else { 1.0 }, *k);
                    }
                }
                Piece::Picture(y) => {
                    if let Some((Some(i), _)) = &shot {
                        let b = rect(r.x, r.y + y - at, i.w as f32 / c.scale, i.h as f32 / c.scale);
                        if seen(b.y, b.h) {
                            let b = rect(b.x + (r.w - b.w) / 2.0, b.y, b.w, b.h);
                            c.picture(i, b, 9.0);
                            c.stroke_round(b, 9.0, 1.0, Color(0x20ffffff));
                        }
                    } else if tall.is_none() {
                        c.fill_round(rect(r.x, r.y + y - at, r.w, PICTURE), 9.0, Color(0x10ffffff));
                    }
                }
                Piece::Demo(y, m) => {
                    let b = rect(r.x, r.y + y - at, r.w, demo::TALL);
                    if seen(b.y, b.h) {
                        let t = moves.then(|| kit.now.saturating_duration_since(*reader.began.get_or_insert(kit.now)).as_secs_f32());
                        demo::draw(kit, skin, c, b, *m, t);
                        reader.due = t.map(|t| kit.now + Duration::from_secs_f32(demo::rest(*m, t)));
                    }
                }
                Piece::Chip(b, g, t, act) => {
                    let b = on(b);
                    if seen(b.y, b.h) {
                        c.fill_round(b, 14.0, Color(if over(b) { 0x2cffffff } else { 0x14ffffff }));
                        kit.glyphs.draw(c, *g, b.x + 9.0, b.y + 6.5, 15.0, MUTED);
                        kit.line(c, b.x + 27.0, b.y + 14.0, b.w - 34.0, t, 12.5, Weight::Medium, SOFT);
                        press.push((b.intersect(&v), act.clone()));
                    }
                }
                Piece::Button(b, g, act) => {
                    let b = on(b);
                    if seen(b.y, b.h) {
                        c.fill_round(b, b.h / 2.0, Color(if over(b) { 0x2cffffff } else { 0x14ffffff }));
                        kit.glyphs.center(c, *g, b, 17.0, TEXT);
                        press.push((b.intersect(&v), act.clone()));
                    }
                }
                Piece::Press(b, act) => {
                    let b = on(b);
                    if seen(b.y, b.h) {
                        if over(b) {
                            c.fill_round(b, 8.0, HOVER);
                        }
                        press.push((b.intersect(&v), act.clone()));
                    }
                }
            }
        }
    });
    reader.pieces = pieces;
    press
}

/// Turn the wheel over it. Whether it was.
pub fn wheel(a: &mut App, x: f32, y: f32, dy: f32, smooth: bool) -> bool {
    let here = matches!(a.details.as_ref().map(|d| &d.art), Some(Art::Doc(_))) && !a.is_home() && a.reader.view.contains(x, y);
    if here {
        a.reader.by(dy * if smooth { 1.0 } else { 5.0 }, smooth);
        a.dirty = true;
    }
    here
}
