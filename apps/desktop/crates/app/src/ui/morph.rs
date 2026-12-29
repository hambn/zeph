//! What is pressed becomes what opens: a button that grows into its menu, and
//! shrinks back into the button when the menu closes.

use paint::canvas::{Rect, rect};

fn between(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// A shape on its way from `from` to `to`. `k` runs from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Morph {
    pub shape: Rect,
    pub radius: f32,
    /// How much of what is inside shows; the button's own face shows the rest.
    pub inside: f32,
}

impl Morph {
    pub fn at(from: Rect, to: Rect, radius: f32, k: f32) -> Morph {
        let k = k.clamp(0.0, 1.0);
        let (l, t) = (between(from.x, to.x, k), between(from.y, to.y, k));
        let (r, b) = (between(from.right(), to.right(), k), between(from.bottom(), to.bottom(), k));
        let shape = rect(l, t, (r - l).max(2.0), (b - t).max(2.0));
        let round = between((from.w.min(from.h) / 2.0).min(18.0), radius, k).min(shape.w.min(shape.h) / 2.0);
        let s = ((k - 0.3) / 0.6).clamp(0.0, 1.0);
        Morph { shape, radius: round, inside: s * s * (3.0 - 2.0 * s) }
    }
}

/// Where a menu of this size goes when it opens from `from`: over it, on the
/// side with room, and never out of `within`.
pub fn place(from: Rect, w: f32, h: f32, within: Rect) -> Rect {
    let x = if from.x + w <= within.right() { from.x } else { from.right() - w };
    let y = if from.y + h <= within.bottom() { from.y } else { from.bottom() - h };
    rect(x.min(within.right() - w).max(within.x), y.min(within.bottom() - h).max(within.y), w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn begins_and_ends_where_it_should() {
        let (a, b) = (rect(10.0, 10.0, 80.0, 34.0), rect(6.0, 0.0, 470.0, 356.0));
        let s = Morph::at(a, b, 16.0, 0.0);
        assert_eq!((s.shape, s.inside), (a, 0.0));
        let e = Morph::at(a, b, 16.0, 1.0);
        assert_eq!((e.shape, e.radius, e.inside), (b, 16.0, 1.0));
    }

    #[test]
    fn stays_inside() {
        let within = rect(0.0, 0.0, 860.0, 560.0);
        let r = place(rect(820.0, 520.0, 36.0, 36.0), 260.0, 180.0, within);
        assert_eq!((r.right(), r.bottom()), (856.0, 556.0));
    }
}
