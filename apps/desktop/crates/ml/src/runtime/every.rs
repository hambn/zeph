//! What is done to each number by itself.

use super::mat::wide;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum One {
    Relu,
    Sigmoid,
    /// Sloped by the first and moved by the second, between 0 and 1.
    HardSigmoid(f32, f32),
    Erf,
    /// x · (1 + erf(x / √2)) / 2
    Gelu,
    Sqrt,
}

/// e to the power of `x`, close enough for a network. Plain steps, so that many
/// are worked out at once.
#[inline(always)]
pub fn exp(x: f32) -> f32 {
    let x = x.clamp(-87.0, 88.0);
    // As 2^n · e^r with a small r. Adding this leaves the whole number in the
    // lowest bits.
    const HALF_UP: f32 = 12_582_912.0;
    let n = x * std::f32::consts::LOG2_E + HALF_UP;
    let bits = n.to_bits();
    let n = n - HALF_UP;
    let r = x - n * 0.693_359_4 + n * 2.121_944_4e-4;
    let p = 1.0 + r * (1.0 + r * (0.5 + r * (0.166_666_67 + r * (0.041_666_66 + r * (0.008_333_33 + r * 0.001_388_9)))));
    f32::from_bits((p.to_bits() as i32).wrapping_add((bits << 23) as i32) as u32)
}

/// Abramowitz and Stegun, 7.1.26.
#[inline(always)]
fn erf(x: f32) -> f32 {
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let p = t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_8 + t * (-1.453_152 + t * 1.061_405_4))));
    (1.0 - p * exp(-a * a)).copysign(x)
}

wide! {
    pub fn each(one: One, v: &mut [f32]) {
        match one {
            One::Relu => v.iter_mut().for_each(|x| *x = x.max(0.0)),
            One::Sigmoid => v.iter_mut().for_each(|x| *x = 1.0 / (1.0 + exp(-*x))),
            One::HardSigmoid(a, b) => v.iter_mut().for_each(|x| *x = (*x * a + b).clamp(0.0, 1.0)),
            One::Erf => v.iter_mut().for_each(|x| *x = erf(*x)),
            One::Gelu => v.iter_mut().for_each(|x| *x *= 0.5 + 0.5 * erf(*x * std::f32::consts::FRAC_1_SQRT_2)),
            One::Sqrt => v.iter_mut().for_each(|x| *x = x.sqrt()),
        }
    }
}

wide! {
    /// Make each row positive and its sum one.
    pub fn softmax(v: &mut [f32], n: usize) {
        for row in v.chunks_exact_mut(n) {
            let top = row.iter().fold(f32::MIN, |a, b| a.max(*b));
            row.iter_mut().for_each(|x| *x = exp(*x - top));
            let k = 1.0 / row.iter().sum::<f32>();
            row.iter_mut().for_each(|x| *x *= k);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Two {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

impl Two {
    #[inline(always)]
    pub fn of(self, a: f32, b: f32) -> f32 {
        match self {
            Two::Add => a + b,
            Two::Sub => a - b,
            Two::Mul => a * b,
            Two::Div => a / b,
            Two::Pow => a.powf(b),
        }
    }
}

/// How the numbers on a side go on: one after the other, or always the same.
pub type Goes = bool;

#[inline(always)]
fn zip(out: &mut [f32], a: (&[f32], Goes), b: (&[f32], Goes), f: impl Fn(f32, f32) -> f32) {
    match (a.1, b.1) {
        (true, true) => out.iter_mut().zip(a.0).zip(b.0).for_each(|((o, a), b)| *o = f(*a, *b)),
        (true, false) => {
            let b = b.0[0];
            out.iter_mut().zip(a.0).for_each(|(o, a)| *o = f(*a, b));
        }
        (false, true) => {
            let a = a.0[0];
            out.iter_mut().zip(b.0).for_each(|(o, b)| *o = f(a, *b));
        }
        (false, false) => out.fill(f(a.0[0], b.0[0])),
    }
}

wide! {
    pub fn both(two: Two, out: &mut [f32], a: (&[f32], Goes), b: (&[f32], Goes)) {
        match two {
            Two::Add => zip(out, a, b, |a, b| a + b),
            Two::Sub => zip(out, a, b, |a, b| a - b),
            Two::Mul => zip(out, a, b, |a, b| a * b),
            Two::Div => zip(out, a, b, |a, b| a / b),
            Two::Pow if !b.1 && b.0[0] == 2.0 => zip(out, a, b, |a, _| a * a),
            Two::Pow => zip(out, a, b, |a, b| a.powf(b)),
        }
    }
}

wide! {
    /// The same into its own left side, or the right one when `turned`.
    pub fn into(two: Two, out: &mut [f32], b: (&[f32], Goes), turned: bool) {
        #[inline(always)]
        fn go(out: &mut [f32], b: (&[f32], Goes), f: impl Fn(f32, f32) -> f32) {
            if b.1 {
                out.iter_mut().zip(b.0).for_each(|(o, b)| *o = f(*o, *b));
            } else {
                let b = b.0[0];
                out.iter_mut().for_each(|o| *o = f(*o, b));
            }
        }
        match (two, turned) {
            (Two::Add, _) => go(out, b, |a, b| a + b),
            (Two::Mul, _) => go(out, b, |a, b| a * b),
            (Two::Sub, false) => go(out, b, |a, b| a - b),
            (Two::Div, false) => go(out, b, |a, b| a / b),
            (Two::Pow, false) if !b.1 && b.0[0] == 2.0 => go(out, b, |a, _| a * a),
            (t, false) => go(out, b, |a, b| t.of(a, b)),
            (t, true) => go(out, b, |a, b| t.of(b, a)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_to_the_real_ones() {
        for i in -400..400 {
            let x = i as f32 / 50.0;
            assert!((exp(x) / x.exp() - 1.0).abs() < 1e-5, "{x}: {} {}", exp(x), x.exp());
        }
        // From tables.
        for (x, y) in [(0.0, 0.0), (0.5, 0.520_499_9), (1.0, 0.842_700_8), (-2.0, -0.995_322_3), (9.0, 1.0)] {
            assert!((erf(x) - y).abs() < 1e-6, "{x}");
        }
        assert!(exp(-1000.0) < 1e-30 && exp(80.0).is_finite());
    }

    #[test]
    fn rows_sum_up_to_one() {
        let mut v = vec![1.0, 2.0, 3.0, 5.0, 5.0, 5.0];
        softmax(&mut v, 3);
        assert!((v[2] - 0.665_240_9).abs() < 1e-5 && (v[3] - 1.0 / 3.0).abs() < 1e-6);
    }
}
