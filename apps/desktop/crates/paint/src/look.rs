//! What applies to everything that is drawn: how round corners are, whether
//! ink is light or dark, and what surfaces in front are made of. The interface
//! is written once, for light ink on dark glass; this changes it on the way
//! to the pixels.

use crate::canvas::Color;
use std::cell::Cell;

/// What floating menus and pills are made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stuff {
    /// Blurs and bends what is beneath.
    #[default]
    Glass,
    /// Thicker and clearer, with a bright rim.
    Liquid,
    /// Blurs evenly and shines nowhere.
    Matt,
    /// One plain colour with an outline.
    Plain,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    /// Dark ink on light surfaces.
    pub light: bool,
    /// Multiplies the roundness of buttons, cards and highlights.
    pub round: f32,
    /// Multiplies how dark shadows are.
    pub shadow: f32,
    pub stuff: Stuff,
    /// The colour of plain surfaces in front.
    pub plain: Color,
}

impl Look {
    pub const NORMAL: Look = Look { light: false, round: 1.0, shadow: 1.0, stuff: Stuff::Glass, plain: Color(0xff2a2d33) };
}

thread_local!(static NOW: Cell<Look> = const { Cell::new(Look::NORMAL) });

/// Every canvas made from now on, on this thread, looks like this.
pub fn set(l: Look) {
    NOW.set(l)
}

pub fn now() -> Look {
    NOW.get()
}

impl Look {
    /// The radius for a corner that was meant to have `radius`.
    pub fn corner(&self, radius: f32, w: f32, h: f32) -> f32 {
        let half = w.min(h) / 2.0;
        // Dots and knobs stay round.
        if self.round == 1.0 || radius <= 0.0 || (radius >= half - 0.01 && half <= 10.0 && (w - h).abs() < 0.5) || half <= 3.0 {
            return radius;
        }
        // A pill is as round as it is high, however large the number.
        (radius.min(half) * self.round).min(half)
    }

    /// The colour a surface or a line gets.
    pub fn surface(&self, c: Color) -> Color {
        if !self.light || c == Color::WHITE {
            return c;
        }
        let (rgb, a) = (c.0 & 0xff_ffff, c.a());
        if pale(rgb) {
            Color(((a * 3 + 2) / 4) << 24 | INK)
        } else if rgb == 0 && a < 0x80 {
            Color((a / 4) << 24)
        } else {
            c
        }
    }

    /// The colour of text and signs.
    pub fn ink(&self, c: Color) -> Color {
        if !self.light || c == Color::WHITE {
            return c;
        }
        if pale(c.0 & 0xff_ffff) {
            // Dark on light needs a little more to be read as well.
            let a = c.a();
            return Color((a + (255 - a) / 5 * (a > 0) as u32) << 24 | INK);
        }
        let l = c.luma();
        if l <= 0.46 { c } else { c.mix(Color(c.a() << 24), 1.0 - 0.46 / l) }
    }
}

const INK: u32 = 0x17191e;
fn pale(rgb: u32) -> bool {
    rgb >> 16 >= 0xf0 && rgb >> 8 & 255 >= 0xf0 && rgb & 255 >= 0xf0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners() {
        let square = Look { round: 0.0, ..Look::NORMAL };
        assert_eq!(square.corner(10.0, 100.0, 30.0), 0.0);
        assert_eq!(square.corner(9.0, 18.0, 18.0), 9.0);
        let more = Look { round: 1.5, ..Look::NORMAL };
        assert_eq!(more.corner(100.0, 100.0, 30.0), 15.0);
        assert_eq!(more.corner(8.0, 100.0, 30.0), 12.0);
        assert_eq!(Look::NORMAL.corner(100.0, 100.0, 30.0), 100.0);
    }

    #[test]
    fn light() {
        let l = Look { light: true, ..Look::NORMAL };
        assert!(l.ink(Color(0xfff4f5f7)).luma() < 0.2);
        assert_eq!(l.ink(Color::WHITE), Color::WHITE);
        assert!((l.ink(Color::rgb(0xffd060)).luma() - 0.46).abs() < 0.02);
        assert_eq!(l.surface(Color(0x20ffffff)).a(), 0x18);
    }
}
