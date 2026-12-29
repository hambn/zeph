//! Other ways to write a number, and what is known of it.

use super::{Answer, make};
use crate::maths::expr::{fraction, gcd, number, plain, raised};
use std::f64::consts::PI;

/// Other ways to write a number.
pub fn forms(v: f64) -> Vec<(String, String)> {
    let mut f: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, v: String| f.push((k.into(), v));
    if v.fract() == 0.0 && v.abs() < 9e15 {
        let n = v.abs() as u64;
        let s = if v < 0.0 { "-" } else { "" };
        if n > 9 {
            add("Hex", format!("{s}0x{n:X}"));
            add("Binary", if n < 1 << 24 { format!("{s}0b{n:b}") } else { format!("{} bits", 64 - n.leading_zeros()) });
            add("Octal", format!("{s}0o{n:o}"));
        }
        if (2..4_000_000_000_000).contains(&n) && v > 0.0 {
            let p = primes(n);
            add("Factors", if p.len() == 1 && p[0].1 == 1 { "Prime".into() } else { factors_text(&p) });
        }
        if (1..4000).contains(&n) && v > 0.0 {
            add("Roman", roman(n as u32));
        }
        if n >= 1000 && n < 1_000_000_000_000_000 {
            add("Words", words(n));
        }
    } else {
        if let Some((p, q)) = fraction(v) {
            if q > 1.0 {
                add("Fraction", format!("{}/{}", number(p), number(q)));
                if p.abs() > q {
                    add("Mixed", format!("{} {}/{}", number((p / q).trunc()), number((p % q).abs()), number(q)));
                }
            }
        }
        if v.abs() >= 0.01 && v.abs() < 1e12 {
            add("Rounded", number((v * 100.0).round() / 100.0));
        }
        if v.abs() < 10.0 && v.abs() > 1e-4 {
            add("Percent", format!("{}%", number(v * 100.0)));
        }
    }
    if v.abs() >= 1e6 || (v != 0.0 && v.abs() < 1e-3) {
        let e = v.abs().log10().floor() as i32;
        add("Scientific", format!("{} × 10{}", number((v / 10f64.powi(e) * 1e8).round() / 1e8), raised(e as i64)));
    }
    f
}

/// √2/2, 3π/4 and the like, from the decimals.
pub(super) fn closed(v: f64) -> Option<String> {
    if v == 0.0 || fraction(v).is_some_and(|f| f.1 < 2000.0) {
        return None;
    }
    let show = |p: f64, q: f64, s: &str| {
        let top = if p.abs() == 1.0 { s.to_string() } else { format!("{}{s}", number(p.abs())) };
        format!("{}{top}{}", if p < 0.0 { "−" } else { "" }, if q == 1.0 { String::new() } else { format!("/{}", number(q)) })
    };
    if let Some((p, q)) = fraction(v / PI).filter(|f| f.1 <= 60.0 && f.0.abs() <= 200.0) {
        return Some(show(p, q, "π"));
    }
    if let Some((p, q)) = fraction(v / std::f64::consts::E).filter(|f| f.1 <= 12.0 && f.0.abs() <= 50.0) {
        return Some(show(p, q, "e"));
    }
    root_form(v * v).map(|s| if v < 0.0 { format!("−{s}") } else { s })
}

/// The square root of a fraction, as people write it.
pub(super) fn root_form(square: f64) -> Option<String> {
    let (p, q) = fraction(square).filter(|f| f.1 <= 400.0 && f.0 < 100_000.0 && f.0 > 0.0)?;
    // √(p/q) = √(pq)/q, with the squares taken out.
    let mut n = p * q;
    let mut out = 1.0;
    let mut k = 2.0;
    while k * k <= n {
        while n % (k * k) == 0.0 {
            n /= k * k;
            out *= k;
        }
        k += 1.0;
    }
    let (a, c) = (out / gcd(out, q), q / gcd(out, q));
    if n == 1.0 {
        return Some(if c == 1.0 { number(a) } else { format!("{}/{}", number(a), number(c)) });
    }
    if n > 5000.0 {
        return None;
    }
    let s = format!("{}√{}", if a == 1.0 { String::new() } else { number(a) }, number(n));
    Some(if c == 1.0 { s } else { format!("{s}/{}", number(c)) })
}

pub(crate) fn roman(mut n: u32) -> String {
    let mut s = String::new();
    for (v, t) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= v {
            s += t;
            n -= v;
        }
    }
    s
}

fn words(n: u64) -> String {
    let names = [(1_000_000_000_000, "trillion"), (1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand")];
    let (k, w) = names.into_iter().find(|x| n >= x.0).unwrap_or((1, ""));
    let v = n as f64 / k as f64;
    let r = (v * 100.0).round() / 100.0;
    format!("{}{} {w}", if (r - v).abs() > 1e-12 { "about " } else { "" }, number(r))
}

pub(crate) fn primes(mut n: u64) -> Vec<(u64, u32)> {
    let mut v: Vec<(u64, u32)> = Vec::new();
    let mut d = 2;
    while d * d <= n {
        let mut k = 0;
        while n % d == 0 {
            n /= d;
            k += 1;
        }
        if k > 0 {
            v.push((d, k));
        }
        d += if d == 2 { 1 } else { 2 };
    }
    if n > 1 {
        v.push((n, 1));
    }
    v
}

pub(crate) fn factors_text(p: &[(u64, u32)]) -> String {
    p.iter().map(|(b, k)| format!("{b}{}", if *k > 1 { raised(*k as i64) } else { String::new() })).collect::<Vec<_>>().join(" × ")
}

pub(super) fn prime(v: f64) -> Option<Answer> {
    if v.fract() != 0.0 || !(0.0..4e12).contains(&v) {
        return None;
    }
    let p = primes(v as u64);
    let yes = p.len() == 1 && p[0].1 == 1;
    let a = make(format!("Is {} prime?", number(v)), if yes { "Yes" } else { "No" }, "Primes");
    let near = |d: i64| (1..2000).map(|k| v as i64 + d * k).find(|n| *n > 1 && primes(*n as u64) == [(*n as u64, 1)]);
    let a = if yes || p.is_empty() { a } else { a.form("Factors", factors_text(&p)) };
    let a = if let Some(n) = near(1) { a.form("Next prime", number(n as f64)) } else { a };
    Some(if let Some(n) = near(-1) { a.form("Prime before", number(n as f64)) } else { a })
}

pub(super) fn share(p: f64, all: f64) -> Option<Answer> {
    if all == 0.0 {
        return None;
    }
    let r = p / all;
    let mut a = make(format!("{} out of {}", number(p), number(all)), format!("{}%", number((r * 1e4).round() / 100.0)), "Percentage");
    a.copy = plain((r * 1e4).round() / 100.0);
    Some(match fraction(r).filter(|f| f.1 > 1.0) {
        Some((p, q)) => a.form("Fraction", format!("{}/{}", number(p), number(q))).form("Decimal", number(r)),
        None => a.form("Decimal", number(r)),
    })
}

pub(crate) fn exactly(v: f64) -> String {
    match fraction(v) {
        Some((p, q)) if q > 1.0 && q < 1000.0 => format!("{}/{}", number(p), number(q)),
        _ => closed(v).unwrap_or_else(|| number((v * 1e10).round() / 1e10)),
    }
}

/// e, π and simple fractions, if a rough value is one.
pub(super) fn closed_near(v: f64) -> Option<f64> {
    let mut c = vec![PI, std::f64::consts::E, PI / 2.0, 1.0 / std::f64::consts::E, std::f64::consts::LN_2];
    c.extend((1..13).flat_map(|q| [(v * q as f64).round() / q as f64]));
    c.into_iter().filter(|c| (c - v).abs() < 3e-6 * (1.0 + v.abs())).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
}
