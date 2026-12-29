//! Equations: where something is nought, one or several at once.

use super::{Answer, make};
use super::forms::{exactly, root_form};
use crate::maths::expr::{X, fraction, number, plain, read};

/// Where a polynomial is nought: real roots written out, then complex ones.
pub(super) fn poly_roots(p: &[f64]) -> Vec<(Option<f64>, String)> {
    match p.len() {
        0 | 1 => vec![],
        2 => {
            let v = -p[0] / p[1];
            vec![(Some(v), exactly(v))]
        }
        3 => {
            let (c, b, a) = (p[0], p[1], p[2]);
            let d = b * b - 4.0 * a * c;
            let mid = -b / (2.0 * a);
            if d.abs() < 1e-12 {
                return vec![(Some(mid), exactly(mid))];
            }
            let square = d.abs() / (4.0 * a * a);
            let off = square.sqrt();
            let tidy = fraction(off).filter(|f| f.1 < 1000.0).is_some();
            let part = root_form(square).unwrap_or_else(|| number(off));
            let m = if mid == 0.0 { String::new() } else { format!("{} ", exactly(mid)) };
            if d < 0.0 {
                let part = if part == "1" { String::new() } else { part };
                return [("−", -1.0), ("+", 1.0)].iter().map(|s| (None, if m.is_empty() { format!("{}{part}i", if s.0 == "+" { "" } else { "−" }) } else { format!("{m}{} {part}i", s.0) })).collect();
            }
            if tidy {
                return [mid - off, mid + off].map(|v| (Some(v), exactly(v))).into();
            }
            [("−", mid - off), ("+", mid + off)].map(|(s, v)| (Some(v), if m.is_empty() { format!("{}{part}", if s == "+" { "" } else { "−" }) } else { format!("{m}{s} {part}") })).into()
        }
        _ => {
            // Take out whole and simple roots, then what is left is easier.
            for v in scan(&|x| p.iter().rev().fold(0.0, |s, c| s * x + c), bound(p)) {
                let near = fraction((v * 1e9).round() / 1e9).filter(|f| f.1 <= 1000.0).map(|f| f.0 / f.1);
                if let Some(r) = near.filter(|r| p.iter().rev().fold(0.0, |s, c| s * r + c).abs() < 1e-9 * p.iter().fold(1.0, |m: f64, c| m.max(c.abs()))) {
                    let mut q = vec![0.0; p.len() - 1];
                    let mut carry = 0.0;
                    for i in (0..q.len()).rev() {
                        carry = p[i + 1] + carry * r;
                        q[i] = carry;
                    }
                    let mut out = vec![(Some(r), exactly(r))];
                    out.extend(poly_roots(&q).into_iter().filter(|x| x.0.is_none_or(|v| (v - r).abs() > 1e-9)));
                    out.sort_by(|a, b| a.0.unwrap_or(f64::MAX).total_cmp(&b.0.unwrap_or(f64::MAX)));
                    return out;
                }
            }
            scan(&|x| p.iter().rev().fold(0.0, |s, c| s * x + c), bound(p)).into_iter().map(|v| (Some(v), exactly(v))).collect()
        }
    }
}

/// Where a polynomial is nought, written out.
pub(crate) fn root_list(p: &[f64]) -> Vec<String> {
    poly_roots(p).into_iter().map(|r| r.1).collect()
}

fn bound(p: &[f64]) -> f64 {
    let l = p[p.len() - 1].abs();
    1.0 + p.iter().fold(0.0, |m: f64, c| m.max(c.abs() / l))
}

/// Zeros between -`r` and `r`, by looking for changes of sign and touches.
pub fn scan(f: &dyn Fn(f64) -> f64, r: f64) -> Vec<f64> {
    zeros(f, -r, r, 4000)
}

pub fn zeros(f: &dyn Fn(f64) -> f64, from: f64, to: f64, steps: usize) -> Vec<f64> {
    let h = (to - from) / steps as f64;
    // A little off centre, so that a zero does not fall on a step.
    let at = |i: usize| from + h * i as f64 + h * 0.013;
    let mut out: Vec<f64> = Vec::new();
    let add = |out: &mut Vec<f64>, v: f64| {
        let v = if v.abs() < 1e-10 { 0.0 } else { v };
        if out.iter().all(|o| (o - v).abs() > h * 0.02 + 1e-9) {
            out.push(v);
        }
    };
    let (mut x0, mut y0, mut before) = (at(0), f(at(0)), f64::NAN);
    for i in 1..=steps {
        let (x1, y1) = (at(i), f(at(i)));
        if y0 == 0.0 {
            add(&mut out, x0);
        } else if y0 * y1 < 0.0 {
            let (mut a, mut b, mut fa) = (x0, x1, y0);
            for _ in 0..80 {
                let m = (a + b) / 2.0;
                let fm = f(m);
                if fm * fa <= 0.0 { b = m } else { (a, fa) = (m, fm) }
            }
            let m = (a + b) / 2.0;
            // A jump, as tan has, is no zero.
            if f(m).abs() < (y0.abs() + y1.abs()) * 0.5 + 1e-9 && f(m).abs() < 1e-6 * (1.0 + y0.abs() + y1.abs()) {
                add(&mut out, m);
            }
        } else if before.is_finite() && y1.is_finite() && y0.abs() <= before.abs() && y0.abs() <= y1.abs() {
            // It may touch nought without crossing.
            let (mut a, mut b) = (x0 - h, x1);
            for _ in 0..90 {
                let (p, q) = (a + (b - a) * 0.382, a + (b - a) * 0.618);
                if f(p).abs() < f(q).abs() { b = q } else { a = p }
            }
            let m = (a + b) / 2.0;
            if f(m).abs() < 1e-12 * (1.0 + before.abs()) + 1e-14 {
                add(&mut out, (m * 1e7).round() / 1e7);
            }
        }
        (x0, before, y0) = (x1, y0, y1);
    }
    out
}

pub(super) fn equation(text: &str) -> Option<Answer> {
    let sides: Vec<Vec<&str>> = text.split([';', '\n']).flat_map(|p| if p.matches('=').count() > 1 { p.split([',']).flat_map(|q| q.split(" and ")).collect::<Vec<_>>() } else { vec![p] }).map(|p| p.split('=').map(str::trim).collect()).collect();
    let mut eqs = Vec::new();
    for s in &sides {
        eqs.push(match s[..] {
            [l, r] if !l.is_empty() && !r.is_empty() => (read(l)?, read(r)?),
            [l] if sides.len() == 1 => (read(l)?, X::Num(0.0)),
            _ => return None,
        });
    }
    if eqs.len() > 1 {
        return system(&eqs);
    }
    let (l, r) = eqs.pop()?;
    let asked = format!("{} = {}", l.write(), r.write());
    let f = X::Sub(Box::new(l.clone()), Box::new(r.clone()));
    let vars = f.vars();
    let x = match vars[..] {
        [] => {
            let (a, b) = (l.eval(&[]), r.eval(&[]));
            let same = (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1.0);
            return Some(make(asked, if same { "True" } else { "False" }, "Comparison").form("Left", number(a)).form("Right", number(b)));
        }
        [x] => x,
        // y = 2x + 1 is something to draw, or to turn round.
        _ => return rearrange(&f, asked, &vars),
    };
    if let Some(p) = f.polynomial(x) {
        if p.len() == 1 {
            return Some(make(asked, if p[0] == 0.0 { "True for every value" } else { "No solution" }, "Equation"));
        }
        let roots = poly_roots(&p);
        let real: Vec<&(Option<f64>, String)> = roots.iter().filter(|r| r.0.is_some()).collect();
        let shown = if real.is_empty() { &roots.iter().collect::<Vec<_>>() } else { &real };
        if shown.is_empty() {
            return Some(make(asked, "No real solution", "Equation"));
        }
        let mut a = make(asked, format!("{x} = {}", shown.iter().map(|r| r.1.as_str()).collect::<Vec<_>>().join(", ")), "Equation");
        a.copy = shown.iter().map(|r| r.0.map_or(r.1.clone(), plain)).collect::<Vec<_>>().join(", ");
        for (i, r) in roots.iter().enumerate() {
            let name = format!("{x}{}", if roots.len() > 1 { char::from_u32(0x2081 + i as u32).unwrap_or(' ').to_string() } else { String::new() });
            let v = r.0.map(|v| number((v * 1e10).round() / 1e10)).filter(|v| *v != r.1);
            a = a.form(&name, match v {
                Some(v) => format!("{} ≈ {v}", r.1),
                None => r.1.clone(),
            });
        }
        if p.len() == 3 {
            a = a.form("Discriminant", number(p[1] * p[1] - 4.0 * p[2] * p[0]));
            let vx = -p[1] / (2.0 * p[2]);
            a = a.form("Vertex", format!("({}, {})", number(vx), number(p[0] - p[1] * p[1] / (4.0 * p[2]))));
        }
        return Some(a);
    }
    let g = |v: f64| f.eval(&[(x, v)]);
    let mut roots = scan(&g, 100.0);
    if roots.is_empty() {
        roots = scan(&g, 10000.0);
    }
    if roots.is_empty() {
        return Some(make(asked, "No real solution found", "Equation"));
    }
    roots.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then(b.total_cmp(a)));
    let many = roots.len() > 6;
    let v: Vec<String> = roots.iter().take(if many { 4 } else { 6 }).map(|v| exactly(*v)).collect();
    let mut a = make(asked, format!("{x} = {}{}", v.join(", "), if many { ", …" } else { "" }), "Equation");
    a.copy = roots.iter().take(6).map(|v| plain((v * 1e10).round() / 1e10)).collect::<Vec<_>>().join(", ");
    for v in roots.iter().take(5) {
        a = a.form(&x.to_string(), number((v * 1e10).round() / 1e10));
    }
    Some(if many { a.form("Solutions", format!("{} between −100 and 100", roots.len())) } else { a })
}

/// Turn an equation with several letters round for one of them.
fn rearrange(f: &X, asked: String, vars: &[char]) -> Option<Answer> {
    let mut a: Option<Answer> = None;
    for v in vars.iter().rev() {
        // f = m·v + c where neither holds v, so v = -c/m.
        let m = f.derive(*v)?.simple();
        if m.has(*v) || m == X::Num(0.0) {
            continue;
        }
        let c = f.put(*v, &X::Num(0.0));
        let s = X::Neg(Box::new(X::Div(Box::new(c), Box::new(m)))).simple().write();
        let told = format!("{v} = {s}");
        // Telling back what was asked is no answer.
        if told == asked {
            continue;
        }
        a = Some(match a {
            None => make(asked.clone(), told, "Rearranged").form(&v.to_string(), s),
            Some(a) => a.form(&v.to_string(), s),
        });
    }
    a
}

/// Several linear equations at once.
fn system(eqs: &[(X, X)]) -> Option<Answer> {
    let f: Vec<X> = eqs.iter().map(|(l, r)| X::Sub(Box::new(l.clone()), Box::new(r.clone()))).collect();
    let mut vars: Vec<char> = f.iter().flat_map(X::vars).collect();
    vars.sort_unstable();
    vars.dedup();
    let n = vars.len();
    if n == 0 || n > 8 || f.len() < n {
        return None;
    }
    let env = |k: Option<usize>, v: f64| -> Vec<(char, f64)> { vars.iter().enumerate().map(|(i, c)| (*c, if Some(i) == k { v } else { 0.0 })).collect() };
    let mut m: Vec<Vec<f64>> = Vec::new();
    for e in &f {
        let c = e.eval(&env(None, 0.0));
        let mut row = Vec::new();
        for k in 0..n {
            let (one, two) = (e.eval(&env(Some(k), 1.0)) - c, e.eval(&env(Some(k), 2.0)) - c);
            if (two - 2.0 * one).abs() > 1e-9 * (1.0 + one.abs()) {
                return None;
            }
            row.push(one);
        }
        row.push(-c);
        // Products such as xy would pass the test above.
        let mixed: Vec<(char, f64)> = vars.iter().enumerate().map(|(i, c)| (*c, 1.5 + i as f64)).collect();
        let want: f64 = c + (0..n).map(|i| row[i] * (1.5 + i as f64)).sum::<f64>();
        if (e.eval(&mixed) - want).abs() > 1e-7 * (1.0 + want.abs()) {
            return None;
        }
        m.push(row);
    }
    for k in 0..n {
        let best = (k..m.len()).max_by(|a, b| m[*a][k].abs().total_cmp(&m[*b][k].abs()))?;
        m.swap(k, best);
        if m[k][k].abs() < 1e-11 {
            return Some(make(eqs.iter().map(|(l, r)| format!("{} = {}", l.write(), r.write())).collect::<Vec<_>>().join(", "), "No single solution", "Equations"));
        }
        for i in 0..m.len() {
            if i != k {
                let t = m[i][k] / m[k][k];
                for j in k..=n {
                    m[i][j] -= t * m[k][j];
                }
            }
        }
    }
    if m[n..].iter().any(|r| r[n].abs() > 1e-9) {
        return Some(make("These equations", "No solution", "Equations"));
    }
    let v: Vec<(char, f64)> = (0..n).map(|k| (vars[k], m[k][n] / m[k][k])).collect();
    let mut a = make(eqs.iter().map(|(l, r)| format!("{} = {}", l.write(), r.write())).collect::<Vec<_>>().join(", "), v.iter().map(|(c, v)| format!("{c} = {}", exactly(*v))).collect::<Vec<_>>().join(", "), "Equations");
    for (c, v) in v {
        a = a.form(&c.to_string(), number(v));
    }
    Some(a)
}
