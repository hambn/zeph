//! What is asked of one function, and where an inequality holds.

use super::{after, sides, tidy, told};
use super::nature::whole;
use super::points::tuple;
use crate::maths::{Answer, area, exactly, make, scan, value};
use crate::maths::expr::{X, fraction, number, read};

fn of_one(t: &str) -> Option<(X, char)> {
    let f = read(t.trim().trim_start_matches("y = ").trim_start_matches("f(x) = "))?;
    match f.vars()[..] {
        [x] => Some((f, x)),
        _ => None,
    }
}

pub(super) fn function(t: &str) -> Option<Answer> {
    if let Some(r) = after(t, &["taylor series of ", "taylor of ", "taylor "]) {
        let (r, n) = [" to ", " degree ", " order "].iter().find_map(|w| r.rsplit_once(w)).map_or((r, Some(5)), |(r, n)| (r, whole(n, 12.0)));
        let (r, at) = [" at ", " around "].iter().find_map(|w| r.split_once(w)).map_or((r, Some(0.0)), |(r, a)| (r, value(a.trim_start_matches(['x', ' ', '=']))));
        let ((f, x), n, at) = (of_one(r)?, n?, at?);
        let (mut d, mut out, mut k) = (f.clone(), X::Num(0.0), 1.0);
        let off = if at == 0.0 { X::Var(x) } else { X::Sub(Box::new(X::Var(x)), Box::new(X::Num(at))) };
        for i in 0..=n {
            if i > 0 {
                d = d.derive(x)?.simple();
                k *= i as f64;
            }
            let c = tidy(d.eval(&[(x, at)]));
            if !c.is_finite() {
                return Some(make(t, "It has no such series there", "Series"));
            }
            if c != 0.0 {
                let c = fraction(c / k).map_or(X::Num(c / k), |(p, q)| if q == 1.0 { X::Num(p) } else { X::Div(Box::new(X::Num(p)), Box::new(X::Num(q))) });
                let power = X::Pow(Box::new(off.clone()), Box::new(X::Num(i as f64)));
                let one = if i == 0 { c } else { X::Mul(Box::new(c), Box::new(power)) };
                out = X::Add(Box::new(out), Box::new(one));
            }
        }
        return Some(make(format!("{} near {x} = {}", f.write(), number(at)), out.simple().write(), "Taylor series"));
    }
    if let Some((r, at)) = after(t, &["tangent to ", "tangent of ", "tangent line to "]).and_then(|r| sides(r, &[" at "])) {
        let ((f, x), at) = (of_one(&r)?, value(at.trim_start_matches(['x', ' ', '=']))?);
        let (y, m) = (f.eval(&[(x, at)]), f.derive(x)?.eval(&[(x, at)]));
        if !y.is_finite() || !m.is_finite() {
            return None;
        }
        let line = |m: f64| X::Add(Box::new(X::Mul(Box::new(X::Num(tidy(m))), Box::new(X::Var(x)))), Box::new(X::Num(tidy(y - m * at)))).simple().write();
        let a = make(format!("Tangent to {} at {x} = {}", f.write(), number(at)), format!("y = {}", line(m)), "Tangent").form("Touches at", tuple(&[at, y])).form("Slope", exactly(m));
        return Some(if m != 0.0 { a.form("At right angles", format!("y = {}", line(-1.0 / m))) } else { a });
    }
    if let Some((f, g)) = after(t, &["area between "]).and_then(|r| sides(r, &[" and "])) {
        let (g, ends) = sides(&g, &[" from "]).map_or((g.clone(), None), |(g, r)| (g, Some(r)));
        let (f, g) = (read(&f)?, read(&g)?);
        let d = X::Sub(Box::new(f.clone()), Box::new(g.clone()));
        let [x] = d.vars()[..] else { return None };
        let at = |v: f64| d.eval(&[(x, v)]);
        let mut cuts = scan(&at, 100.0);
        cuts.sort_by(f64::total_cmp);
        if let Some(r) = ends {
            let (a, b) = sides(&r, &[" to "])?;
            let (a, b) = (value(&a)?, value(&b)?);
            cuts.retain(|c| *c > a && *c < b);
            cuts.insert(0, a);
            cuts.push(b);
        }
        if cuts.len() < 2 {
            return Some(make(t, "They enclose nothing", "Area"));
        }
        let v: f64 = cuts.windows(2).map(|w| area(&at, w[0], w[1]).abs()).sum();
        let mut a = told(format!("Between {} and {}", f.write(), g.write()), tidy(v), "Area");
        if exactly(v) != a.result {
            a = a.form("Exactly", exactly(v));
        }
        return Some(a.form("They meet at", cuts.iter().map(|c| format!("{x} = {}", exactly(*c))).collect::<Vec<_>>().join(", ")));
    }
    if let Some((f, r)) = after(t, &["table of ", "table "]).and_then(|r| sides(r, &[" from "])) {
        let (a, b) = sides(&r, &[" to "])?;
        let (b, step) = sides(&b, &[" step ", " by "]).map_or((b.clone(), Some(1.0)), |(b, s)| (b, value(&s)));
        let ((f, x), a, b, s) = (of_one(&f)?, value(&a)?, value(&b)?, step.filter(|s| *s > 0.0)?);
        let n = ((b - a) / s + 1e-9).floor();
        if !(0.0..=40.0).contains(&n) {
            return None;
        }
        let rows: Vec<(String, String)> = (0..=n as usize).map(|i| tidy(a + s * i as f64)).map(|v| (number(v), number(tidy(f.eval(&[(x, v)]))))).collect();
        let mut out = make(format!("{}, {x} from {} to {}", f.write(), number(a), number(b)), format!("{} values", rows.len()), "Table");
        out.copy = rows.iter().map(|(x, y)| format!("{x}\t{y}")).collect::<Vec<_>>().join("\n");
        out.forms = rows.into_iter().map(|(v, y)| (format!("{x} = {v}"), y)).collect();
        return Some(out);
    }
    if let Some(r) = after(t, &["extrema of ", "turning points of ", "minimum of ", "maximum of "]) {
        let (f, x) = of_one(r)?;
        let d = f.derive(x)?;
        let bend = d.derive(x)?;
        let v = scan(&|v| d.eval(&[(x, v)]), 50.0);
        let only = if t.starts_with("min") { 1 } else if t.starts_with("max") { -1 } else { 0 };
        let mut found: Vec<(f64, f64, &str)> = v.iter().map(|p| (*p, f.eval(&[(x, *p)]), bend.eval(&[(x, *p)]))).filter(|p| p.1.is_finite()).map(|(p, y, b)| (p, y, if b > 1e-9 { "Lowest" } else if b < -1e-9 { "Highest" } else { "Flat" })).collect();
        if only != 0 {
            found.retain(|p| p.2 == if only == 1 { "Lowest" } else { "Highest" });
        }
        found.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        let Some(first) = found.first() else { return Some(make(f.write(), "None", "Turning points")) };
        let mut a = make(f.write(), tuple(&[first.0, first.1]), "Turning points");
        for p in found.iter().take(8) {
            a = a.form(p.2, format!("{} at {x} = {}", exactly(p.1), exactly(p.0)));
        }
        return Some(a);
    }
    None
}

/// "x^2 < 4": where it holds.
pub(super) fn inequality(t: &str) -> Option<Answer> {
    let t = t.trim_start_matches("solve ").replace("<=", "≤").replace(">=", "≥");
    let at = t.find(['<', '>', '≤', '≥'])?;
    let sign = t[at..].chars().next()?;
    let (l, r) = (read(&t[..at])?, read(&t[at + sign.len_utf8()..])?);
    let asked = format!("{} {sign} {}", l.write(), r.write());
    let d = X::Sub(Box::new(l), Box::new(r));
    let (less, equal) = (matches!(sign, '<' | '≤'), matches!(sign, '≤' | '≥'));
    let holds = |v: f64| v.is_finite() && if less { v < 0.0 } else { v > 0.0 };
    let x = match d.vars()[..] {
        [] => {
            let v = d.eval(&[]);
            return Some(make(asked, if holds(v) || equal && v == 0.0 { "True" } else { "False" }, "Comparison"));
        }
        [x] => x,
        _ => return None,
    };
    let f = |v: f64| d.eval(&[(x, v)]);
    let far = if d.polynomial(x).is_some() { 1000.0 } else { 100.0 };
    let mut cuts: Vec<(f64, bool)> = scan(&f, far).into_iter().map(|c| (c, equal)).collect();
    for c in scan(&|v| 1.0 / f(v), far) {
        if cuts.iter().all(|k| (k.0 - c).abs() > 1e-6) {
            cuts.push((c, false));
        }
    }
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    // From cut to cut: where it holds, joined where the cut itself holds too.
    let (n, mut parts) = (cuts.len(), Vec::<(Option<(f64, bool)>, Option<(f64, bool)>)>::new());
    for i in 0..=n {
        let a = if i == 0 { None } else { Some(cuts[i - 1]) };
        let b = cuts.get(i).copied();
        let mid = match (a, b) {
            (Some(a), Some(b)) => (a.0 + b.0) / 2.0,
            (Some(a), None) => a.0 + 1.0,
            (None, Some(b)) => b.0 - 1.0,
            _ => 0.137,
        };
        if holds(f(mid)) {
            match parts.last_mut() {
                Some(p) if a.is_some_and(|a| a.1) && p.1 == a => p.1 = b,
                _ => parts.push((a, b)),
            }
        } else if let Some(c) = a.filter(|c| c.1 && !parts.last().is_some_and(|p| p.1 == Some(*c)) && !b.is_some_and(|_| false)) {
            // Only the very point.
            let ahead = holds(f(mid));
            if !ahead {
                parts.push((Some(c), Some(c)));
            }
        }
    }
    let say = |p: &(Option<(f64, bool)>, Option<(f64, bool)>)| {
        let s = |c: bool| if c { "≤" } else { "<" };
        match p {
            (Some(a), Some(b)) if a == b => format!("{x} = {}", exactly(a.0)),
            (Some(a), Some(b)) => format!("{} {} {x} {} {}", exactly(a.0), s(a.1), s(b.1), exactly(b.0)),
            (Some(a), None) => format!("{x} {} {}", if a.1 { "≥" } else { ">" }, exactly(a.0)),
            (None, Some(b)) => format!("{x} {} {}", s(b.1), exactly(b.0)),
            _ => format!("Every {x}"),
        }
    };
    if parts.is_empty() {
        return Some(make(asked, "Never", "Inequality"));
    }
    let more = parts.len() > 4;
    let r = parts.iter().take(4).map(say).collect::<Vec<_>>().join(" or ");
    let mut a = make(asked, if more { r + " or …" } else { r }, "Inequality");
    if n > 0 && n < 7 {
        a = a.form("Changes at", cuts.iter().map(|c| format!("{x} = {}", exactly(c.0))).collect::<Vec<_>>().join(", "));
    }
    Some(a)
}
