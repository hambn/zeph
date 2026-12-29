//! Expressions: reading them, their value, their derivative, and writing
//! them back the way people do.

mod derive;
mod number;
mod read;
mod simplify;
mod write;
pub use number::{fraction, number, plain, pretty, raised};
pub use read::{is_named, read};

use std::f64::consts::{E, PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[rustfmt::skip]
pub enum F {
    Sin, Cos, Tan, Sec, Csc, Cot, Asin, Acos, Atan, Atan2, Sinh, Cosh, Tanh, Asinh, Acosh, Atanh,
    Sqrt, Cbrt, Root, Exp, Ln, Log, Log2, Abs, Floor, Ceil, Round, Trunc, Sign,
    Min, Max, Mean, Median, Stdev, Sum, Hypot, Gcd, Lcm, Fact, Choose, Perm, Mod,
    And, Or, Xor, Shl, Shr,
}

/// Longest first where one begins another.
#[rustfmt::skip]
const FUNCTIONS: &[(&str, F)] = &[
    ("arcsinh", F::Asinh), ("arccosh", F::Acosh), ("arctanh", F::Atanh), ("arcsin", F::Asin), ("arccos", F::Acos), ("arctan", F::Atan),
    ("asinh", F::Asinh), ("acosh", F::Acosh), ("atanh", F::Atanh), ("atan2", F::Atan2), ("asin", F::Asin), ("acos", F::Acos), ("atan", F::Atan),
    ("sinh", F::Sinh), ("cosh", F::Cosh), ("tanh", F::Tanh), ("sin", F::Sin), ("cos", F::Cos), ("tan", F::Tan),
    ("sec", F::Sec), ("csc", F::Csc), ("cot", F::Cot),
    ("sqrt", F::Sqrt), ("√", F::Sqrt), ("cbrt", F::Cbrt), ("∛", F::Cbrt), ("root", F::Root), ("exp", F::Exp), ("ln", F::Ln),
    ("log10", F::Log), ("log2", F::Log2), ("log", F::Log), ("lg", F::Log2), ("abs", F::Abs),
    ("floor", F::Floor), ("ceil", F::Ceil), ("round", F::Round), ("trunc", F::Trunc), ("sign", F::Sign), ("sgn", F::Sign),
    ("min", F::Min), ("max", F::Max), ("average", F::Mean), ("mean", F::Mean), ("avg", F::Mean), ("median", F::Median),
    ("stdev", F::Stdev), ("std", F::Stdev), ("sum", F::Sum), ("hypot", F::Hypot), ("gcd", F::Gcd), ("lcm", F::Lcm),
    ("factorial", F::Fact), ("choose", F::Choose), ("ncr", F::Choose), ("npr", F::Perm), ("mod", F::Mod),
];

impl F {
    pub fn name(self) -> &'static str {
        match self {
            F::Exp => "exp",
            F::Sqrt => "√",
            f => FUNCTIONS.iter().rev().find(|x| x.1 == f).map_or("?", |x| x.0),
        }
    }

    /// How many arguments it takes, at least and at most.
    fn takes(self) -> (usize, usize) {
        match self {
            F::Min | F::Max | F::Mean | F::Median | F::Stdev | F::Sum | F::Hypot | F::Gcd | F::Lcm => (1, usize::MAX),
            F::Atan2 | F::Root | F::Choose | F::Perm | F::Mod | F::And | F::Or | F::Xor | F::Shl | F::Shr => (2, 2),
            F::Log | F::Round => (1, 2),
            _ => (1, 1),
        }
    }

    pub fn of(self, a: &[f64]) -> f64 {
        let x = a[0];
        let y = a.get(1).copied().unwrap_or(0.0);
        let whole = |f: fn(i64, i64) -> i64| if a.iter().all(|v| v.fract() == 0.0 && v.abs() < 9e15) { f(x as i64, y as i64) as f64 } else { f64::NAN };
        match self {
            F::Sin => tidy(x.sin()),
            F::Cos => tidy(x.cos()),
            F::Tan => if tidy(x.cos()) == 0.0 { f64::NAN } else { tidy(x.tan()) },
            F::Sec => 1.0 / tidy(x.cos()),
            F::Csc => 1.0 / tidy(x.sin()),
            F::Cot => tidy(x.cos()) / tidy(x.sin()),
            F::Asin => x.asin(),
            F::Acos => x.acos(),
            F::Atan => x.atan(),
            F::Atan2 => x.atan2(y),
            F::Sinh => x.sinh(),
            F::Cosh => x.cosh(),
            F::Tanh => x.tanh(),
            F::Asinh => x.asinh(),
            F::Acosh => x.acosh(),
            F::Atanh => x.atanh(),
            F::Sqrt => x.sqrt(),
            F::Cbrt => x.cbrt(),
            F::Root => power(y, 1.0 / x),
            F::Exp => x.exp(),
            F::Ln => x.ln(),
            F::Log if a.len() > 1 => x.ln() / y.ln(),
            F::Log => x.log10(),
            F::Log2 => x.log2(),
            F::Abs => x.abs(),
            F::Floor => x.floor(),
            F::Ceil => x.ceil(),
            F::Round => {
                let k = 10f64.powi(y as i32);
                (x * k).round() / k
            }
            F::Trunc => x.trunc(),
            F::Sign => if x == 0.0 { 0.0 } else { x.signum() },
            F::Min => a.iter().copied().fold(f64::INFINITY, f64::min),
            F::Max => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            F::Sum => a.iter().sum(),
            F::Mean => a.iter().sum::<f64>() / a.len() as f64,
            F::Median => {
                let mut v = a.to_vec();
                v.sort_by(f64::total_cmp);
                (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
            }
            F::Stdev => {
                let m = a.iter().sum::<f64>() / a.len() as f64;
                (a.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (a.len().max(2) - 1) as f64).sqrt()
            }
            F::Hypot => a.iter().map(|v| v * v).sum::<f64>().sqrt(),
            F::Gcd | F::Lcm => a.iter().copied().reduce(|p, q| {
                let g = gcd(p, q);
                if self == F::Gcd { g } else if g == 0.0 { 0.0 } else { (p / g * q).abs() }
            }).unwrap_or(f64::NAN),
            F::Fact => factorial(x),
            F::Choose if y > x => 0.0,
            F::Choose => (0..y.min(x - y) as u64).fold(1.0, |r, i| r * (x - i as f64) / (i as f64 + 1.0)).round(),
            F::Perm => (0..y as u64).fold(1.0, |r, i| r * (x - i as f64)),
            F::Mod => if y == 0.0 { f64::NAN } else { x - y * (x / y).floor() },
            F::And => whole(|a, b| a & b),
            F::Or => whole(|a, b| a | b),
            F::Xor => whole(|a, b| a ^ b),
            F::Shl => if (0.0..=62.0).contains(&y) { x * 2f64.powf(y) } else { f64::NAN },
            F::Shr => if (0.0..=62.0).contains(&y) { (x / 2f64.powf(y)).floor() } else { f64::NAN },
        }
    }
}

/// sin(π) is nought, whatever the last bit says.
fn tidy(v: f64) -> f64 {
    if v.abs() < 1e-15 { 0.0 } else { v }
}

pub fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = (a.abs(), b.abs());
    if a.fract() != 0.0 || b.fract() != 0.0 || a > 9e15 || b > 9e15 {
        return f64::NAN;
    }
    while b > 0.0 {
        (a, b) = (b, a % b);
    }
    a
}

fn factorial(x: f64) -> f64 {
    if x < 0.0 {
        return f64::NAN;
    }
    if x.fract() == 0.0 {
        return (1..=x.min(171.0) as u64).fold(1.0, |r, i| r * i as f64);
    }
    // Gamma, by Lanczos.
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.5203681218851, -1259.1392167224028, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507343278686905, -0.13857109526572012, 9.984_369_578_019_572e-6, 1.5056327351493116e-7];
    let a = G.iter().enumerate().skip(1).fold(G[0], |a, (i, g)| a + g / (x + i as f64));
    let t = x + 7.5;
    TAU.sqrt() * t.powf(x + 0.5) * (-t).exp() * a
}

/// Odd roots of negative numbers are real.
fn power(a: f64, b: f64) -> f64 {
    if a < 0.0 && b.fract() != 0.0 {
        let n = 1.0 / b;
        if (n - n.round()).abs() < 1e-9 && n.round() % 2.0 != 0.0 {
            return -(-a).powf(b);
        }
    }
    a.powf(b)
}

#[derive(Clone, PartialEq, Debug)]
pub enum X {
    Num(f64),
    /// π, e, τ or φ.
    Const(char),
    Var(char),
    Neg(Box<X>),
    Add(Box<X>, Box<X>),
    Sub(Box<X>, Box<X>),
    Mul(Box<X>, Box<X>),
    Div(Box<X>, Box<X>),
    Pow(Box<X>, Box<X>),
    Percent(Box<X>),
    Call(F, Vec<X>),
}
use X::*;

fn b(x: X) -> Box<X> {
    Box::new(x)
}

/// What the letters stand for.
pub type Env<'a> = &'a [(char, f64)];

impl X {
    pub fn eval(&self, v: Env) -> f64 {
        match self {
            Num(n) => *n,
            Const(c) => match c {
                'π' => PI,
                'e' => E,
                'τ' => TAU,
                _ => std::f64::consts::GOLDEN_RATIO,
            },
            Var(c) => v.iter().find(|x| x.0 == *c).map_or(f64::NAN, |x| x.1),
            Neg(a) => -a.eval(v),
            Add(a, b) => a.eval(v) + b.eval(v),
            Sub(a, b) => a.eval(v) - b.eval(v),
            Mul(a, b) => a.eval(v) * b.eval(v),
            Div(a, b) => a.eval(v) / b.eval(v),
            Pow(a, b) => power(a.eval(v), b.eval(v)),
            Percent(a) => a.eval(v) / 100.0,
            Call(f, a) if a.len() == 1 => f.of(&[a[0].eval(v)]),
            Call(f, a) => f.of(&a.iter().map(|x| x.eval(v)).collect::<Vec<_>>()),
        }
    }

    pub fn parts(&self) -> Vec<&X> {
        match self {
            Num(_) | Const(_) | Var(_) => vec![],
            Neg(a) | Percent(a) => vec![a],
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => vec![a, b],
            Call(_, v) => v.iter().collect(),
        }
    }

    /// The letters in it that stand for something unknown.
    pub fn vars(&self) -> Vec<char> {
        let mut out = match self {
            Var(c) => vec![*c],
            _ => self.parts().into_iter().flat_map(X::vars).collect(),
        };
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn has(&self, x: char) -> bool {
        matches!(self, Var(c) if *c == x) || self.parts().iter().any(|p| p.has(x))
    }

    /// With a letter replaced.
    pub fn put(&self, x: char, y: &X) -> X {
        let p = |a: &X| b(a.put(x, y));
        match self {
            Var(c) if *c == x => y.clone(),
            Num(_) | Const(_) | Var(_) => self.clone(),
            Neg(a) => Neg(p(a)),
            Percent(a) => Percent(p(a)),
            Add(a, c) => Add(p(a), p(c)),
            Sub(a, c) => Sub(p(a), p(c)),
            Mul(a, c) => Mul(p(a), p(c)),
            Div(a, c) => Div(p(a), p(c)),
            Pow(a, c) => Pow(p(a), p(c)),
            Call(f, v) => Call(*f, v.iter().map(|a| a.put(x, y)).collect()),
        }
    }

    /// Its coefficients if it is a polynomial, the constant first.
    pub fn polynomial(&self, x: char) -> Option<Vec<f64>> {
        let trim = |mut v: Vec<f64>| {
            while v.len() > 1 && v.last().is_some_and(|l| l.abs() < 1e-12) {
                v.pop();
            }
            v
        };
        Some(trim(match self {
            s if !s.has(x) => vec![Some(s.eval(&[])).filter(|v| v.is_finite())?],
            Var(_) => vec![0.0, 1.0],
            Neg(a) => a.polynomial(x)?.into_iter().map(|v| -v).collect(),
            Percent(a) => a.polynomial(x)?.into_iter().map(|v| v / 100.0).collect(),
            Add(p, q) | Sub(p, q) => {
                let (p, mut q) = (p.polynomial(x)?, q.polynomial(x)?);
                if let Sub(..) = self {
                    q.iter_mut().for_each(|v| *v = -*v);
                }
                (0..p.len().max(q.len())).map(|i| p.get(i).unwrap_or(&0.0) + q.get(i).unwrap_or(&0.0)).collect()
            }
            Mul(p, q) => multiply(&p.polynomial(x)?, &q.polynomial(x)?),
            Div(p, q) => {
                let q = q.polynomial(x)?;
                if q.len() > 1 || q[0] == 0.0 {
                    return None;
                }
                p.polynomial(x)?.into_iter().map(|v| v / q[0]).collect()
            }
            Pow(p, n) => {
                let n = if n.has(x) { return None } else { n.eval(&[]) };
                if n.fract() != 0.0 || !(0.0..=40.0).contains(&n) {
                    return None;
                }
                let p = p.polynomial(x)?;
                (0..n as usize).fold(vec![1.0], |r, _| multiply(&r, &p))
            }
            _ => return None,
        }))
        .filter(|v| v.len() < 60)
    }
}

pub fn multiply(p: &[f64], q: &[f64]) -> Vec<f64> {
    let mut o = vec![0.0; p.len() + q.len() - 1];
    for (i, a) in p.iter().enumerate() {
        for (j, c) in q.iter().enumerate() {
            o[i + j] += a * c;
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(s: &str) -> f64 {
        read(s).unwrap_or_else(|| panic!("cannot read {s}")).eval(&[('x', 2.0), ('y', 3.0)])
    }

    #[test]
    fn values() {
        for (s, want) in [
            ("1 + 2 * 3", 7.0), ("2^3^2", 512.0), ("-2^2", -4.0), ("2x^2", 8.0), ("xy", 6.0), ("1,234.5 + 1", 1235.5), ("max(1,200, 3)", 200.0),
            ("80 + 15%", 92.0), ("15% of 80", 12.0), ("20% off 50", 40.0), ("17 % 5", 2.0), ("17 mod 5", 2.0), ("sin 90°", 1.0), ("sin(pi/6)", 0.5),
            ("sin^2(x) + cos^2(x)", 1.0), ("5!", 120.0), ("|3 - 10|", 7.0), ("0xff + 0b11", 258.0), ("2(3+4)", 14.0), ("√16", 4.0), ("sqrt 16 + 9", 13.0),
            ("(-8)^(1/3)", -2.0), ("10 choose 3", 120.0), ("log(8, 2)", 3.0), ("5 squared", 25.0), ("square root of 81", 9.0), ("6 xor 3", 5.0), ("1 << 10", 1024.0),
            ("mean(1, 2, 6)", 3.0), ("1e3 + 1", 1001.0), ("(1 + 2", 3.0), ("4!!", 6.204484017332394e23), ("gcd(12, 18)", 6.0),
        ] {
            let got = v(s);
            assert!((got - want).abs() <= 1e-9 * want.abs().max(1.0), "{s} gave {got}, not {want}");
        }
        for s in ["1 +", "hello!there?", "2 3", ")", "", "sin()"] {
            assert!(read(s).is_none(), "{s}");
        }
        assert!(read(&"(".repeat(500)).is_none());
    }

    #[test]
    fn numbers() {
        assert_eq!(number(0.1 + 0.2), "0.3");
        assert_eq!(number(1234567.5), "1,234,567.5");
        assert_eq!(number(1.5e21), "1.5 × 10²¹");
        assert_eq!(plain(-1e-9), "-1e-9");
        assert_eq!(fraction(0.375), Some((3.0, 8.0)));
        assert_eq!(fraction(PI), None);
    }

    #[test]
    fn derivatives() {
        for (s, want) in [
            ("x^2", "2x"), ("x^3/3", "x²"), ("sin(x)", "cos(x)"), ("3x^2 + 2x + 1", "6x + 2"), ("sin(2x)", "2cos(2x)"), ("ln(x)", "1/x"), ("e^x", "e^x"), ("cos x", "−sin(x)"), ("5", "0"), ("sqrt(x)", "1/(2√x)"),
        ] {
            assert_eq!(read(s).unwrap().derive('x').unwrap().simple().write(), want, "{s}");
        }
        // Against small differences, for the ones too long to write out.
        for s in ["x^x", "tan(x)^2 / x", "atan(x^2) e^(-x)", "log(x) + 2^x", "sqrt(1 + x^2) sin(3x)"] {
            let f = read(s).unwrap();
            let d = f.derive('x').unwrap();
            for x in [0.7, 1.9] {
                let near = (f.eval(&[('x', x + 1e-6)]) - f.eval(&[('x', x - 1e-6)])) / 2e-6;
                assert!((d.eval(&[('x', x)]) - near).abs() < 1e-4, "{s} at {x}");
                assert!((d.simple().eval(&[('x', x)]) - near).abs() < 1e-4, "{s} simplified: {}", d.simple().write());
            }
        }
    }

    #[test]
    fn writing() {
        for (s, want) in [("2*x+3*x", "5x"), ("(x+1)(x+1)", "(x + 1)²"), ("x*x*x", "x³"), ("2x/4", "x/2"), ("x - -3", "x + 3"), ("3 pi x", "3πx"), ("x^2 - 5x + 6", "x² − 5x + 6")] {
            assert_eq!(read(s).unwrap().simple().write(), want, "{s}");
        }
    }
}
