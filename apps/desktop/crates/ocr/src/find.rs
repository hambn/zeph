//! From how likely each point of a picture is in the middle of a line to where
//! the lines are.

use crate::line::Line;

/// A point is in a line from here on, and a line is one from there on.
const POINT: u8 = 51;
const LEAST: f32 = 0.45 * 255.0;
/// The network marks lines thinner than they are, for them not to touch. This
/// is how much is put back.
const MORE: f32 = 1.4;

/// A line that was found and how sure it is, from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub line: Line,
    pub sure: f32,
}

/// The lines in a picture of `w` points a row.
pub fn lines(at: &[u8], w: usize) -> Vec<Found> {
    // Every run of points in a row, and those that touch in the row above.
    struct Run {
        y: usize,
        from: usize,
        to: usize,
        sum: u32,
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut of: Vec<usize> = Vec::new();
    fn first(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    let (mut above, mut here) = (0, 0);
    for (y, row) in at.chunks_exact(w.max(1)).enumerate() {
        let mut x = 0;
        while let Some(n) = row[x..].iter().position(|p| *p > POINT) {
            let from = x + n;
            let to = row[from..].iter().position(|p| *p <= POINT).map_or(w, |n| from + n);
            let i = runs.len();
            runs.push(Run { y, from, to, sum: row[from..to].iter().map(|p| u32::from(*p)).sum() });
            of.push(i);
            while above < here && runs[above].to < from {
                above += 1;
            }
            // Corners touch, too.
            let mut j = above;
            while j < here && runs[j].from <= to {
                let (a, b) = (first(&mut of, i), first(&mut of, j));
                of[a.max(b)] = a.min(b);
                j += 1;
            }
            x = to;
        }
        (above, here) = (here, runs.len());
    }
    let mut parts: Vec<Vec<usize>> = Vec::new();
    let mut place = vec![usize::MAX; runs.len()];
    for i in 0..runs.len() {
        let f = first(&mut of, i);
        if place[f] == usize::MAX {
            place[f] = parts.len();
            parts.push(Vec::new());
        }
        parts[place[f]].push(i);
    }
    let one = |part: Vec<usize>| {
        let (n, sum) = part.iter().fold((0, 0u64), |(n, s), i| (n + runs[*i].to - runs[*i].from, s + u64::from(runs[*i].sum)));
        let sure = sum as f32 / n as f32;
        if n < 12 || sure < LEAST {
            return None;
        }
        let corners = part.iter().flat_map(|i| {
            let r = &runs[*i];
            let (a, b, y) = (r.from as f32, r.to as f32, r.y as f32);
            [(a, y), (a, y + 1.0), (b, y), (b, y + 1.0)]
        });
        let mut l = smallest(hull(corners.collect()))?;
        let more = l.long * l.high * MORE / (l.long + l.high);
        l.long += more;
        l.high += more;
        (l.high > 4.0).then_some(Found { line: l, sure: sure / 255.0 })
    };
    parts.into_iter().filter_map(one).collect()
}

type Point = (f32, f32);

fn turn(a: Point, b: Point, c: Point) -> f32 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

/// The points a string around all of them would touch.
fn hull(mut p: Vec<Point>) -> Vec<Point> {
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    let half = |points: &mut dyn Iterator<Item = &Point>| {
        let mut out: Vec<Point> = Vec::new();
        for c in points {
            while let [.., a, b] = out[..]
                && turn(a, b, *c) <= 0.0
            {
                out.pop();
            }
            out.push(*c);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter());
    out.extend(half(&mut p.iter().rev()));
    out
}

/// The smallest box around them, which lies along one of the sides. It goes to
/// the right, unless it is much higher than wide: then it goes down.
fn smallest(p: Vec<Point>) -> Option<Line> {
    let mut best: Option<(f32, Line)> = None;
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let n = (b.0 - a.0).hypot(b.1 - a.1);
        let (dx, dy) = ((b.0 - a.0) / n, (b.1 - a.1) / n);
        let (mut s, mut t) = ((f32::MAX, f32::MIN), (f32::MAX, f32::MIN));
        for q in &p {
            let (u, v) = (q.0 * dx + q.1 * dy, q.1 * dx - q.0 * dy);
            s = (s.0.min(u), s.1.max(u));
            t = (t.0.min(v), t.1.max(v));
        }
        let (long, high) = (s.1 - s.0, t.1 - t.0);
        // Straight ones win when it makes no difference.
        let size = long * high * if dx.abs().max(dy.abs()) > 0.9999 { 0.97 } else { 1.0 };
        if best.as_ref().is_none_or(|b| size < b.0) {
            let (u, v) = ((s.0 + s.1) / 2.0, (t.0 + t.1) / 2.0);
            best = Some((size, Line { middle: (u * dx - v * dy, u * dy + v * dx), way: (dx, dy), long, high }));
        }
    }
    let mut l = best?.1;
    if l.way.0.abs() < l.way.1.abs() {
        l = Line { way: (l.way.1, -l.way.0), long: l.high, high: l.long, ..l };
    }
    if l.high >= 1.5 * l.long {
        l = Line { way: (-l.way.1, l.way.0), long: l.high, high: l.long, ..l };
        return Some(if l.way.1 < 0.0 { l.turned() } else { l });
    }
    Some(if l.way.0 < 0.0 { l.turned() } else { l })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(w: usize, h: usize, inside: impl Fn(f32, f32) -> bool) -> Vec<u8> {
        (0..w * h).map(|i| if inside((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) { 230 } else { 10 }).collect()
    }

    #[test]
    fn finds_lines_that_do_not_touch() {
        let at = drawn(200, 60, |x, y| (10.0..150.0).contains(&x) && ((10.0..20.0).contains(&y) || (30.0..40.0).contains(&y)));
        let v = lines(&at, 200);
        assert_eq!(v.len(), 2);
        let l = v[0].line;
        assert!((l.middle.0 - 80.0).abs() < 0.1 && (l.middle.1 - 15.0).abs() < 0.1 && l.way == (1.0, 0.0), "{l:?}");
        assert!((l.high - 23.07).abs() < 0.1 && (l.long - 153.07).abs() < 0.1, "{l:?}");
        assert!(v[0].sure > 0.85);
        assert!(lines(&drawn(50, 50, |_, _| false), 50).is_empty() && lines(&[], 0).is_empty());
    }

    #[test]
    fn finds_lines_at_an_angle() {
        for degrees in [-40.0f32, -10.0, 3.0, 25.0, 80.0, 90.0] {
            let (s, c) = degrees.to_radians().sin_cos();
            let at = drawn(300, 300, |x, y| {
                let (x, y) = (x - 150.0, y - 150.0);
                (x * c + y * s).abs() < 100.0 && (y * c - x * s).abs() < 8.0
            });
            let v = lines(&at, 300);
            assert_eq!(v.len(), 1);
            let l = v[0].line;
            assert!((l.way.0 * c + l.way.1 * s) > 0.998 && l.long > l.high * 4.0, "{degrees}: {l:?}");
        }
    }

    #[test]
    fn one_line_in_the_form_of_a_u() {
        // Its arms begin apart from each other.
        let at = drawn(60, 60, |x, y| (10.0..50.0).contains(&x) && (10.0..50.0).contains(&y) && !((20.0..40.0).contains(&x) && y < 40.0));
        assert_eq!(lines(&at, 60).len(), 1);
    }
}
