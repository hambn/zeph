//! Rewriting: expanding, factoring, and adding up a series.

use super::{Answer, letter, make, value};
use super::calculus::from_poly;
use super::equations::poly_roots;
use super::forms::{factors_text, forms, primes};
use crate::maths::expr::{fraction, multiply, number, plain, raised, read};

pub(super) fn rewrite(s: &str, expand: bool) -> Option<Answer> {
    let f = read(s)?;
    let x = letter(&f);
    let out = match x.and_then(|x| Some((x, f.polynomial(x)?))) {
        Some((x, p)) if expand || p.len() < 4 => from_poly(&p, x),
        _ => f.simple(),
    };
    let mut a = make(f.write(), out.write(), if expand { "Expanded" } else { "Simplified" });
    if let Some(p) = x.and_then(|x| f.polynomial(x)) {
        if p.len() > 2 {
            a = a.form("Degree", (p.len() - 1).to_string());
        }
    }
    Some(a)
}

pub(super) fn factor(s: &str) -> Option<Answer> {
    let f = read(s)?;
    if f.vars().is_empty() {
        let v = f.eval(&[]);
        if v.fract() != 0.0 || !(2.0..4e12).contains(&v) {
            return None;
        }
        let p = primes(v as u64);
        let n = v as u64;
        let mut d: Vec<u64> = (1..=(n as f64).sqrt() as u64).take(2_000_000).filter(|k| n % k == 0).flat_map(|k| [k, n / k]).collect();
        d.sort_unstable();
        d.dedup();
        let some = d.iter().take(24).map(u64::to_string).collect::<Vec<_>>().join(", ");
        return Some(make(number(v), if p.len() == 1 && p[0].1 == 1 { "Prime".into() } else { factors_text(&p) }, "Factors").form("Divisors", d.len().to_string()).form("They are", some));
    }
    let x = letter(&f)?;
    let p = f.polynomial(x)?;
    let mut left = p.clone();
    let mut parts: Vec<(String, u32)> = Vec::new();
    let mut k = *p.last()?;
    for (r, _) in poly_roots(&p) {
        let Some((n, d)) = r.and_then(fraction).filter(|f| f.1 < 1000.0) else { continue };
        let mut times = 0;
        while left.len() > 1 {
            let v = left.iter().rev().fold(0.0, |s, c| s * (n / d) + c);
            if v.abs() > 1e-7 * left.iter().fold(1.0, |m: f64, c| m.max(c.abs())) {
                break;
            }
            let mut q = vec![0.0; left.len() - 1];
            let mut carry = 0.0;
            for i in (0..q.len()).rev() {
                carry = left[i + 1] + carry * n / d;
                q[i] = (carry * 1e10).round() / 1e10;
            }
            left = q;
            times += 1;
        }
        if times > 0 {
            k /= d.powi(times as i32);
            let t = from_poly(&[-n, d], x).write();
            parts.push((if n == 0.0 { t } else { format!("({t})") }, times));
        }
    }
    if parts.is_empty() {
        return Some(make(f.write(), f.simple().write(), "It has no simple factors"));
    }
    if left.len() > 1 {
        let l = *left.last()?;
        let whole = left.iter().all(|c| (c / l).fract().abs() < 1e-9);
        let rest: Vec<f64> = if whole { left.iter().map(|c| c / l).collect() } else { left.clone() };
        if !whole {
            k /= l;
        }
        parts.push((format!("({})", from_poly(&rest, x).write()), 1));
    }
    let front = if (k - 1.0).abs() < 1e-9 { String::new() } else if (k + 1.0).abs() < 1e-9 { "−".into() } else { number(k) };
    let body: String = parts.iter().map(|(t, n)| if *n > 1 { format!("{t}{}", raised(*n as i64)) } else { t.clone() }).collect();
    let _ = multiply;
    Some(make(f.write(), format!("{front}{body}"), "Factors"))
}

/// "n^2 for n from 1 to 10"
pub(super) fn series(s: &str, add: bool) -> Option<Answer> {
    let (f, r) = s.split_once(" from ")?;
    let (f, x) = f.split_once(" for ").map_or((f, None), |(f, x)| (f, x.trim().chars().next()));
    let (from, to) = r.split_once(" to ")?;
    let f = read(f)?;
    let from = from.trim();
    let from = from.split_once('=').map_or(from, |p| p.1);
    let x = x.or_else(|| letter(&f))?;
    let (a, b) = (value(from)?.ceil(), value(to)?.floor());
    if b - a > 2_000_000.0 {
        return None;
    }
    let mut v = if add { 0.0 } else { 1.0 };
    let mut k = a;
    while k <= b {
        let t = f.eval(&[(x, k)]);
        v = if add { v + t } else { v * t };
        k += 1.0;
    }
    let mut r = make(format!("{} {}, {x} = {} to {}", if add { "∑" } else { "∏" }, f.write(), number(a), number(b)), number(v), if add { "Sum" } else { "Product" });
    r.copy = plain(v);
    r.forms = forms(v);
    Some(r)
}
