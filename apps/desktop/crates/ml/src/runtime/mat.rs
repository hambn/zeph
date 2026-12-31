//! Multiplying tables of numbers, which is nearly all the work there is.
//!
//! Plain code, built twice: for any processor, and for those that multiply and
//! add eight numbers at a time.

/// Whether this processor has the fast way.
#[cfg(target_arch = "x86_64")]
pub fn fast() -> bool {
    std::is_x86_feature_detected!("avx2") && std::is_x86_feature_detected!("fma")
}

/// A function that is built for both, and picks the right one. In it, `FMA`
/// says which it is.
macro_rules! wide {
    ($(#[$m:meta])* $v:vis fn $name:ident($($a:ident: $t:ty),* $(,)?) $body:block) => {
        $(#[$m])*
        $v fn $name($($a: $t),*) {
            #[inline(always)]
            #[allow(clippy::extra_unused_type_parameters)]
            fn run<const FMA: bool>($($a: $t),*) $body
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2,fma")]
                fn eight($($a: $t),*) {
                    run::<true>($($a),*)
                }
                if $crate::runtime::mat::fast() {
                    // Safe: the processor was just asked.
                    return unsafe { eight($($a),*) };
                }
            }
            run::<{ cfg!(target_arch = "aarch64") }>($($a),*)
        }
    };
}
pub(crate) use wide;

/// Columns that are worked on together, and rows.
const WIDE: usize = 16;
const HIGH: usize = 6;

/// A table laid out for `mul`: strips of 16 columns, one after another.
#[derive(Clone, Debug)]
pub struct Packed {
    strips: Vec<f32>,
    pub rows: usize,
    pub columns: usize,
}

impl Packed {
    /// `at(row, column)` gives the numbers.
    pub fn new(rows: usize, columns: usize, at: impl Fn(usize, usize) -> f32) -> Packed {
        let mut strips = vec![0.0; columns.div_ceil(WIDE) * WIDE * rows];
        for (s, strip) in strips.chunks_exact_mut((WIDE * rows).max(1)).enumerate() {
            for (r, row) in strip.as_chunks_mut::<WIDE>().0.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate().take(columns - s * WIDE) {
                    *v = at(r, s * WIDE + c);
                }
            }
        }
        Packed { strips, rows, columns }
    }

    /// Make each column stronger or weaker.
    pub fn scale(&mut self, times: &[f32]) {
        for (strip, times) in self.strips.chunks_exact_mut((WIDE * self.rows).max(1)).zip(times.chunks(WIDE)) {
            strip.as_chunks_mut::<WIDE>().0.iter_mut().for_each(|r| r.iter_mut().zip(times).for_each(|(v, t)| *v *= t));
        }
    }
}

#[inline(always)]
fn add<const FMA: bool>(s: f32, a: f32, b: f32) -> f32 {
    if FMA { a.mul_add(b, s) } else { s + a * b }
}

/// `M` rows of the left table with one strip of the right one.
#[inline(always)]
fn tile<const FMA: bool, const M: usize>(a: &[f32], across: usize, strip: &[f32], out: &mut [f32], step: usize, columns: usize) {
    let mut sum = [[0f32; WIDE]; M];
    let rows = strip.as_chunks::<WIDE>().0;
    let left: [&[f32]; M] = std::array::from_fn(|m| &a[m * across..][..rows.len()]);
    #[allow(clippy::needless_range_loop)] // It is only made one step for all of them this way.
    for i in 0..rows.len() {
        let b = rows[i];
        for m in 0..M {
            let x = left[m][i];
            for k in 0..WIDE {
                sum[m][k] = add::<FMA>(sum[m][k], x, b[k]);
            }
        }
    }
    for (m, s) in sum.iter().enumerate() {
        for (o, s) in out[m * step..][..columns].iter_mut().zip(s) {
            *o += s;
        }
    }
}

/// So many numbers of the left table are worked on at once, for them to stay
/// close to the processor.
const NEAR: usize = 24_576;

wide! {
    /// Add `a` times `b` to `out`. `a` has `rows` rows, `across` apart, and rows
    /// of `out` are `step` apart.
    pub fn mul(a: &[f32], across: usize, rows: usize, b: &Packed, out: &mut [f32], step: usize) {
        if b.rows == 0 {
            return;
        }
        let some = (NEAR / across.max(1) / HIGH).max(1) * HIGH;
        for from in (0..rows).step_by(some) {
            let to = (from + some).min(rows);
            for (s, strip) in b.strips.chunks_exact(WIDE * b.rows).enumerate() {
                let columns = (b.columns - s * WIDE).min(WIDE);
                for m in (from..to).step_by(HIGH) {
                    let a = &a[m * across..];
                    let out = &mut out[m * step + s * WIDE..];
                    match to - m {
                        1 => tile::<FMA, 1>(a, across, strip, out, step, columns),
                        2 => tile::<FMA, 2>(a, across, strip, out, step, columns),
                        3 => tile::<FMA, 3>(a, across, strip, out, step, columns),
                        4 => tile::<FMA, 4>(a, across, strip, out, step, columns),
                        5 => tile::<FMA, 5>(a, across, strip, out, step, columns),
                        _ => tile::<FMA, 6>(a, across, strip, out, step, columns),
                    }
                }
            }
        }
    }
}

/// `W` channels of one place: what `taps` says of the places around, each
/// channel by itself.
#[inline(always)]
fn thin<const FMA: bool, const W: usize>(a: &[f32], by: &[f32], c: usize, taps: &[(usize, usize)], from: usize, out: &mut [f32]) {
    let out: &mut [f32; W] = (&mut out[from..from + W]).try_into().unwrap();
    let mut sum = *out;
    for (place, row) in taps {
        let a: &[f32; W] = a[place * c + from..][..W].try_into().unwrap();
        let b: &[f32; W] = by[row * c + from..][..W].try_into().unwrap();
        for i in 0..W {
            sum[i] = add::<FMA>(sum[i], a[i], b[i]);
        }
    }
    *out = sum;
}

wide! {
    /// Filter each of `c` channels by itself, for places that follow each other
    /// in `out` and are `step` apart in `a`. `taps` has the places around the
    /// first of them, and the row of the filter for each. Adds to `out`.
    pub fn alone(a: &[f32], by: &[f32], c: usize, taps: &[(usize, usize)], step: usize, out: &mut [f32]) {
        for (i, out) in out.chunks_exact_mut(c).enumerate() {
            let a = &a[i * step * c..];
            let mut from = 0;
            while from < c {
                match c - from {
                    32.. => { thin::<FMA, 32>(a, by, c, taps, from, out); from += 32; }
                    8.. => { thin::<FMA, 8>(a, by, c, taps, from, out); from += 8; }
                    _ => { thin::<FMA, 1>(a, by, c, taps, from, out); from += 1; }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_by_hand() {
        for (rows, inner, columns) in [(1, 1, 1), (6, 3, 16), (7, 5, 17), (13, 40, 35), (150, 200, 3)] {
            let a: Vec<f32> = (0..rows * inner).map(|i| (i * 7 % 11) as f32 - 5.0).collect();
            let b: Vec<f32> = (0..inner * columns).map(|i| (i * 5 % 13) as f32 - 6.0).collect();
            let p = Packed::new(inner, columns, |r, c| b[r * columns + c]);
            let mut out = vec![1.0; rows * columns];
            mul(&a, inner, rows, &p, &mut out, columns);
            for r in 0..rows {
                for c in 0..columns {
                    let v: f32 = 1.0 + (0..inner).map(|i| a[r * inner + i] * b[i * columns + c]).sum::<f32>();
                    assert_eq!(out[r * columns + c], v);
                }
            }
        }
    }

    #[test]
    fn channels_by_themselves() {
        let c = 43;
        let a: Vec<f32> = (0..9 * c).map(|i| (i % 17) as f32).collect();
        let by: Vec<f32> = (0..2 * c).map(|i| (i % 5) as f32 - 2.0).collect();
        let mut out = vec![0.5; 4 * c];
        alone(&a, &by, c, &[(0, 1), (2, 0)], 2, &mut out);
        for p in 0..4 {
            for i in 0..c {
                assert_eq!(out[p * c + i], 0.5 + a[p * 2 * c + i] * by[c + i] + a[(p * 2 + 2) * c + i] * by[i]);
            }
        }
    }
}
