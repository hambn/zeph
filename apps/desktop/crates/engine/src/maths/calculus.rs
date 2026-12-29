//! Derivatives, integrals and limits.

use super::{Answer, letter, make, value};
use super::equations::scan;
use super::forms::{closed, closed_near, exactly};
use crate::maths::expr::{F, X, fraction, number, plain, read};

pub(super) fn derivative(s: &str) -> Option<Answer> {
    let (s, at) = s.split_once(" at ").map_or((s, None), |(s, a)| (s, value(a.trim_start_matches("x").trim_start_matches([' ', '=']))));
    let f = read(s)?;
    let x = letter(&f)?;
    let d = f.derive(x)?.simple();
    let mut a = make(format!("d/d{x} {}", f.at_brackets()), d.write(), "Derivative");
    if let Some(p) = at {
        let v = d.eval(&[(x, p)]);
        a.result = number(v);
        a.copy = plain(v);
        a = a.form("Derivative", d.write()).form("Slope at", number(p));
    }
    if let Some(d2) = d.derive(x).map(|d| d.simple()) {
        a = a.form("Second", d2.write());
    }
    let z = scan(&|v| d.eval(&[(x, v)]), 50.0);
    if !z.is_empty() && z.len() < 4 && d.has(x) {
        a = a.form("Flat at", z.iter().map(|v| format!("{x} = {}", exactly(*v))).collect::<Vec<_>>().join(", "));
    }
    Some(a)
}

pub(super) fn integral(s: &str) -> Option<Answer> {
    let s = s.trim_end_matches(" dx");
    if let Some((f, r)) = s.split_once(" from ") {
        let (from, to) = r.split_once(" to ")?;
        let f = read(f.trim_end_matches(" dx"))?;
        let x = letter(&f)?;
        let end = |s: &str| match s.trim() {
            "infinity" | "inf" | "∞" => Some(f64::INFINITY),
            "-infinity" | "-inf" | "-∞" => Some(f64::NEG_INFINITY),
            s => value(s),
        };
        let (a, b) = (end(from)?, end(to)?);
        let g = |v: f64| f.eval(&[(x, v)]);
        let v = area(&g, a, b);
        let asked = format!("∫ {} d{x}, {} to {}", f.write(), number(a), number(b));
        if !v.is_finite() {
            return Some(make(asked, "It has no finite value", "Integral"));
        }
        let v = if (v - v.round()).abs() < 1e-9 { v.round() } else { (v * 1e11).round() / 1e11 };
        let mut r = make(asked, number(v), "Integral");
        r.copy = plain(v);
        if let Some(c) = closed(v).or_else(|| fraction(v).filter(|f| f.1 > 1.0 && f.1 < 1000.0).map(|(p, q)| format!("{}/{}", number(p), number(q)))) {
            r = r.form("Exactly", c);
        }
        if let Some(i) = whole(&f.simple(), x) {
            r = r.form("Antiderivative", i.simple().write());
        }
        return Some(if a.is_finite() && b.is_finite() && a != b { r.form("Average", number(v / (b - a))) } else { r });
    }
    let f = read(s)?;
    let x = letter(&f)?;
    let result = match whole(&f.simple(), x) {
        Some(i) => format!("{} + C", i.simple().write()),
        None => "Only between two ends: add “from 0 to 1”".into(),
    };
    Some(make(format!("∫ {} d{x}", f.write()), result, "Integral"))
}

/// An antiderivative, for the forms that come up most.
pub(super) fn whole(f: &X, x: char) -> Option<X> {
    let bx = Box::new;
    if !f.has(x) {
        return Some(X::Mul(bx(f.clone()), bx(X::Var(x))));
    }
    // What stands in a·x + b.
    let inner = |u: &X| u.polynomial(x).filter(|p| p.len() == 2).map(|p| p[1]);
    let over = |t: X, k: f64| X::Div(bx(t), bx(X::Num(k)));
    Some(match f {
        X::Var(_) => over(X::Pow(bx(f.clone()), bx(X::Num(2.0))), 2.0),
        X::Neg(a) => X::Neg(bx(whole(a, x)?)),
        X::Add(a, b) => X::Add(bx(whole(a, x)?), bx(whole(b, x)?)),
        X::Sub(a, b) => X::Sub(bx(whole(a, x)?), bx(whole(b, x)?)),
        X::Mul(a, b) if !a.has(x) => X::Mul(a.clone(), bx(whole(b, x)?)),
        X::Mul(a, b) if !b.has(x) => X::Mul(b.clone(), bx(whole(a, x)?)),
        // By parts: the polynomial loses a power every time.
        X::Mul(a, b) => {
            let (p, g) = match (a.polynomial(x), b.polynomial(x)) {
                (Some(p), None) => (p, b),
                (None, Some(p)) => (p, a),
                _ => return None,
            };
            if p.len() > 8 {
                return None;
            }
            if **g == X::Call(F::Ln, vec![X::Var(x)]) {
                let up: Vec<f64> = std::iter::once(0.0).chain(p.iter().enumerate().map(|(i, c)| c / (i + 1) as f64)).collect();
                let rest: Vec<f64> = std::iter::once(0.0).chain(p.iter().enumerate().map(|(i, c)| c / ((i + 1) * (i + 1)) as f64)).collect();
                return Some(X::Sub(bx(X::Mul(bx(from_poly(&up, x)), g.clone())), bx(from_poly(&rest, x))));
            }
            if !matches!(&**g, X::Call(F::Sin | F::Cos | F::Exp, _)) && !matches!(&**g, X::Pow(p, _) if !p.has(x)) {
                return None;
            }
            let whole_g = whole(g, x)?.simple();
            let less: Vec<f64> = p.iter().enumerate().skip(1).map(|(i, c)| c * i as f64).collect();
            let first = X::Mul(bx(from_poly(&p, x)), bx(whole_g.clone()));
            if less.is_empty() { first } else { X::Sub(bx(first), bx(whole(&X::Mul(bx(from_poly(&less, x)), bx(whole_g)).simple(), x)?)) }
        }
        X::Div(a, b) if !b.has(x) => X::Div(bx(whole(a, x)?), b.clone()),
        X::Div(a, b) if !a.has(x) => {
            let u = match &**b {
                X::Pow(p, n) => whole(&X::Pow(p.clone(), bx(X::Neg(n.clone()).simple())), x)?,
                X::Call(F::Sqrt, v) => whole(&X::Pow(bx(v[0].clone()), bx(X::Num(-0.5))), x)?,
                b => over(X::Call(F::Ln, vec![X::Call(F::Abs, vec![b.clone()])]), inner(b)?),
            };
            X::Mul(a.clone(), bx(u))
        }
        X::Pow(p, n) if !n.has(x) => {
            let (k, n) = (inner(p)?, n.eval(&[]));
            if n == -1.0 {
                over(X::Call(F::Ln, vec![X::Call(F::Abs, vec![*p.clone()])]), k)
            } else {
                over(X::Pow(p.clone(), bx(X::Num(n + 1.0))), k * (n + 1.0))
            }
        }
        X::Pow(p, n) if !p.has(x) => X::Div(bx(f.clone()), bx(X::Mul(bx(X::Num(inner(n)?)), bx(X::Call(F::Ln, vec![*p.clone()]))))),
        X::Call(g, v) if v.len() == 1 => {
            let u = v[0].clone();
            let k = inner(&u)?;
            let call = |f: F| X::Call(f, vec![u.clone()]);
            over(match g {
                F::Sin => X::Neg(bx(call(F::Cos))),
                F::Cos => call(F::Sin),
                F::Exp => call(F::Exp),
                F::Sinh => call(F::Cosh),
                F::Cosh => call(F::Sinh),
                F::Tan => X::Neg(bx(X::Call(F::Ln, vec![X::Call(F::Abs, vec![call(F::Cos)])]))),
                F::Ln => X::Sub(bx(X::Mul(bx(u.clone()), bx(call(F::Ln)))), bx(u.clone())),
                F::Sqrt => over(X::Pow(bx(u.clone()), bx(X::Num(1.5))), 1.5),
                _ => return None,
            }, k)
        }
        _ => {
            // A product may still be a polynomial.
            let p = f.polynomial(x)?;
            from_poly(&std::iter::once(0.0).chain(p.iter().enumerate().map(|(i, c)| c / (i + 1) as f64)).collect::<Vec<_>>(), x)
        }
    })
}

pub(super) fn from_poly(p: &[f64], x: char) -> X {
    let mut s = X::Num(p[0]);
    for (i, c) in p.iter().enumerate().skip(1) {
        s = X::Add(Box::new(s), Box::new(X::Mul(Box::new(X::Num(*c)), Box::new(X::Pow(Box::new(X::Var(x)), Box::new(X::Num(i as f64)))))));
    }
    s.simple()
}

/// Gauss and Kronrod, splitting where the two disagree.
pub fn area(f: &dyn Fn(f64) -> f64, a: f64, b: f64) -> f64 {
    if a > b {
        return -area(f, b, a);
    }
    if a.is_infinite() || b.is_infinite() {
        // Fold the line onto -1 to 1.
        let g = |t: f64| {
            let d = 1.0 - t * t;
            let v = f(t / d) * (1.0 + t * t) / (d * d);
            if v.is_finite() { v } else { 0.0 }
        };
        let to = |x: f64| if x == f64::INFINITY { 1.0 } else if x == f64::NEG_INFINITY { -1.0 } else if x == 0.0 { 0.0 } else { ((1.0 + 4.0 * x * x).sqrt() - 1.0) / (2.0 * x) };
        let (a, b) = (to(a), to(b));
        return part(&g, a, b, 1e-11, 40);
    }
    part(f, a, b, 1e-11, 40)
}

#[rustfmt::skip]
pub(super) fn part(f: &dyn Fn(f64) -> f64, a: f64, b: f64, eps: f64, deep: u32) -> f64 {
    const N: [f64; 8] = [0.991455371120813, 0.949107912342759, 0.864864423359769, 0.741531185599394, 0.586087235467691, 0.405845151377397, 0.207784955007898, 0.0];
    const K: [f64; 8] = [0.022935322010529, 0.063092092629979, 0.104790010322250, 0.140653259715525, 0.169004726639267, 0.190350578064785, 0.204432940075298, 0.209482141084728];
    const G: [f64; 4] = [0.129484966168870, 0.279705391489277, 0.381830050505119, 0.417959183673469];
    let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
    let (mut k, mut g) = (0.0, 0.0);
    for i in 0..8 {
        let s = if i == 7 { f(m) } else { f(m - h * N[i]) + f(m + h * N[i]) };
        k += K[i] * s;
        if i % 2 == 1 { g += G[i / 2] * s }
    }
    if deep == 0 || ((k - g) * h).abs() <= eps * (1.0 + (k * h).abs()) {
        return k * h;
    }
    if !k.is_finite() && deep < 30 { return f64::NAN }
    part(f, a, m, eps / 2.0, deep - 1) + part(f, m, b, eps / 2.0, deep - 1)
}

pub(super) fn limit(s: &str) -> Option<Answer> {
    let (f, p) = s.split_once(" as ")?;
    let f = read(f)?;
    let (x, to) = p.split_once(" to ").or_else(|| p.split_once("->")).or_else(|| p.split_once('→'))?;
    let x = x.trim().trim_end_matches(" goes").trim_end_matches(" approaches").trim().chars().next()?;
    let g = |v: f64| f.eval(&[(x, v)]);
    // Come closer from each side and see where it settles.
    let near = |at: &dyn Fn(f64) -> f64| {
        let v: Vec<f64> = (2..14).map(|k| at(2f64.powi(-k * 2))).collect();
        if v.iter().any(|v| v.is_nan()) {
            return None;
        }
        let mut best = (f64::MAX, v[0]);
        for w in v.windows(3) {
            let d = (w[2] - w[1]).abs();
            if d < best.0 {
                best = (d, w[2]);
            }
        }
        if v[11].abs() > 1e5 && v[11].abs() > v[6].abs() * 4.0 { Some(v[11].signum() * f64::INFINITY) } else { (best.0 < 1e-3 * (1.0 + best.1.abs())).then_some(best.1) }
    };
    let (l, asked) = match to.trim() {
        "infinity" | "inf" | "∞" => (near(&|h| g(1.0 / h)), "∞".to_string()),
        "-infinity" | "-inf" | "-∞" => (near(&|h| g(-1.0 / h)), "−∞".to_string()),
        t => {
            let c = value(t)?;
            let (l, r) = (near(&|h| g(c - h)), near(&|h| g(c + h)));
            let both = match (l, r) {
                (Some(l), Some(r)) if l == r || (l - r).abs() < 1e-3 * (1.0 + l.abs()) => Some(if l.is_infinite() { l } else { (l + r) / 2.0 }),
                (Some(_), Some(_)) => None,
                (l, r) => l.or(r),
            };
            (both, number(c))
        }
    };
    let asked = format!("{} as {x} → {asked}", f.write());
    Some(match l {
        Some(v) => {
            let r = (v * 1e5).round() / 1e5;
            let v = if (v - r).abs() < 2e-6 * (1.0 + v.abs()) { closed_near(v).unwrap_or(r) } else { v };
            let mut a = make(asked, number(v), "Limit");
            a.copy = plain(v);
            match closed(v) {
                Some(c) => a.form("Exactly", c),
                None => a,
            }
        }
        None => make(asked, "There is none", "Limit"),
    })
}
