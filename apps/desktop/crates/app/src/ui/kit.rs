//! What both windows draw with: text, icons, keys and scrollbars.

use crate::item::Icon;
use crate::ui::glyphs::Glyphs;
use crate::ui::pics::Pics;
use crate::ui::skin::ACCENT;
use crate::work::Work;
use host::{Frame, Part};
use paint::canvas::{Canvas, Color, Fill, Rect, rect};
use paint::changes::{Memory, Sheet};
use paint::text::{Fonts, Weight, style};
use std::time::{Duration, Instant};

pub const TEXT: Color = Color(0xfff4f5f7);
pub const MUTED: Color = Color(0xa3f0f2f6);
pub const FAINT: Color = Color(0x6cf0f2f6);
pub const LINE: Color = Color(0x14ffffff);
pub const HOVER: Color = Color(0x0fffffff);
pub const CHOSEN: Color = Color(0x1effffff);
pub const CARD: Color = Color(0x0dffffff);

/// What drawing needs besides what is drawn.
pub struct Kit {
    pub fonts: Fonts,
    pub glyphs: Glyphs,
    pub pics: Pics,
    pub work: Work,
    pub accent: Color,
    /// The time that this frame shows.
    pub now: Instant,
    /// What was painted last, so that only what changed is painted anew.
    pub painted: Memory,
}

/// How long a message is new, and how long it takes to go.
const COMES: f32 = 0.12;
const GOES: f32 = 0.25;

/// How much of a message that stays for `all` seconds is to be seen.
pub fn told(age: Duration, all: f32) -> f32 {
    let t = age.as_secs_f32();
    (t / COMES).min(1.0).min(((all - t) / GOES).clamp(0.0, 1.0))
}

/// How long nothing about it changes from now on.
pub fn told_rests(age: Duration, all: f32) -> Option<Duration> {
    let t = age.as_secs_f32();
    // The last frame of its coming has to be over too.
    (t > COMES * 1.5 && t < all - GOES).then(|| Duration::from_secs_f32(all - GOES - t))
}

/// Paint a frame with `draw`, which may be asked to more than once. Returns the
/// parts that look different from the frame before.
pub fn paint<A>(a: &mut A, kit: fn(&mut A) -> &mut Kit, f: Frame, draw: fn(&mut A, &mut Canvas)) -> Vec<Part> {
    let mut painted = std::mem::take(&mut kit(a).painted);
    let sheet = Sheet { px: f.px, w: f.w, h: f.h, scale: f.scale, kept: f.kept };
    let parts = painted.paint(sheet, &mut |c| draw(a, c));
    kit(a).painted = painted;
    parts.iter().map(|p| [p.x0, p.y0, p.x1, p.y1]).collect()
}

/// How large those at the back of a [`Kit::fan`] are.
pub const BEHIND: f32 = 0.76;

impl Kit {
    /// The accent stays plain until a skin is worn.
    pub fn new(fonts: Fonts, work: Work) -> Kit {
        Kit { fonts, glyphs: Glyphs::default(), pics: Pics::new(), work, accent: ACCENT, now: Instant::now(), painted: Memory::default() }
    }

    pub fn icon(&mut self, c: &mut Canvas, i: &Icon, r: Rect) {
        let px = (r.w * c.scale).round() as usize;
        match i {
            Icon::Theme(n) => {
                if let Some(p) = self.pics.icon(n, px) {
                    c.picture(&p, r, 0.0);
                }
            }
            Icon::File(path, n) => match self.pics.photo(&mut self.work, path, px, px).0 {
                Some(p) => {
                    let (w, h) = (p.w as f32 / c.scale, p.h as f32 / c.scale);
                    c.picture(&p, rect(r.x + (r.w - w) / 2.0, r.y + (r.h - h) / 2.0, w, h), (r.w * 0.1).max(3.0));
                }
                None => {
                    if let Some(p) = self.pics.icon(n, px) {
                        c.picture(&p, r, 0.0);
                    }
                }
            },
            Icon::Line(g, color) => self.glyphs.center(c, *g, r, r.w * if r.w > 40.0 { 0.86 } else { 0.84 }, *color),
            Icon::Emoji(e) => {
                let s = r.w * 0.86;
                let w = self.fonts.width(e, s, Weight::Regular);
                self.fonts.draw(c, r.x + (r.w - w) / 2.0, r.y + r.h * 0.8, e, style(s, Weight::Regular, TEXT));
            }
            Icon::Swatch(k) => {
                let r = r.inset(r.w * 0.06);
                c.fill_round(r, r.w * 0.26, *k);
                c.stroke_round(r, r.w * 0.26, 1.0, Color(0x40ffffff));
            }
        }
    }

    /// Up to three of them as one: the first in front, the others beside it.
    pub fn fan(&mut self, c: &mut Canvas, icons: &[Icon], r: Rect) {
        let s = r.w * BEHIND;
        for (k, side) in [(2, 0.6), (1, -0.6)] {
            if let Some(i) = icons.get(k) {
                c.faded(0.5, |c| self.icon(c, i, rect(r.x + (r.w - s) / 2.0 + side * r.w, r.y + (r.h - s) / 2.0, s, s)));
            }
        }
        if let Some(i) = icons.first() {
            self.icon(c, i, r);
        }
    }

    /// One line, cut where it no longer fits. `y` is the middle.
    pub fn line(&mut self, c: &mut Canvas, x: f32, y: f32, max: f32, t: &str, size: f32, w: Weight, color: Color) -> f32 {
        let t = self.fonts.fit(t, size, w, max);
        let base = y + self.fonts.cap(size, w) / 2.0;
        self.fonts.draw(c, x, base, &t, style(size, w, color))
    }

    pub fn right(&mut self, c: &mut Canvas, x: f32, y: f32, max: f32, t: &str, size: f32, w: Weight, color: Color) -> f32 {
        let t = self.fonts.fit(t, size, w, max);
        let wide = self.fonts.width(&t, size, w);
        self.line(c, x - wide, y, max + 1.0, &t, size, w, color);
        wide
    }

    pub fn middle(&mut self, c: &mut Canvas, r: Rect, t: &str, size: f32, w: Weight, color: Color) {
        let t = self.fonts.fit(t, size, w, r.w);
        self.fonts.centered(c, r, &t, style(size, w, color));
    }

    /// Keys as small caps on a faint plate, ending at `x`.
    pub fn keys(&mut self, c: &mut Canvas, x: f32, y: f32, keys: &str, color: Color) -> f32 {
        let mut x = x;
        for k in keys.split('+').rev() {
            let k = match k {
                "Enter" => "↵",
                "Left" => "←",
                "Right" => "→",
                "Up" => "↑",
                "Down" => "↓",
                "Delete" => "Del",
                k => k,
            };
            let w = (self.fonts.width(k, 11.5, Weight::Medium) + 11.0).max(20.0);
            x -= w;
            let r = rect(x, y - 10.0, w, 20.0);
            c.fill_round(r, 5.0, color.fade(0.13));
            self.middle(c, r, k, 11.5, Weight::Medium, color);
            x -= 4.0;
        }
        x
    }
}

pub fn card(c: &mut Canvas, r: Rect) {
    c.fill_round(r, 13.0, CARD);
    c.stroke_round(r, 13.0, 1.0, Fill::Down(Color(0x1cffffff), Color(0x0affffff)));
}

/// Where the handle of a scrollbar begins, and how long it is.
pub fn thumb(view: Rect, at: f32, total: f32) -> (f32, f32) {
    let h = (view.h * view.h / total.max(1.0)).max(28.0).min(view.h - 8.0);
    (view.y + 4.0 + (view.h - h - 8.0) * (at / (total - view.h).max(1.0)).clamp(0.0, 1.0), h)
}

pub fn scroll_bar(c: &mut Canvas, x: f32, view: Rect, at: f32, total: f32, k: f32) {
    if total <= view.h || k <= 0.0 {
        return;
    }
    let (y, h) = thumb(view, at, total);
    c.fill_round(rect(x, y, 3.0, h), 1.5, Color(0x60ffffff).fade(k));
}
