//! Points and vectors.

use super::{tidy, told};
use crate::maths::{Answer, exactly, make, value};
use crate::maths::expr::{number, plain};

/// "(1, 2) and (4, 6)": all that stands in brackets with commas, and the rest.
fn tuples(t: &str) -> Option<(Vec<Vec<f64>>, String)> {
    let (mut v, mut rest, mut open) = (Vec::new(), String::new(), None);
    for (i, c) in t.char_indices() {
        match (c, open) {
            ('(', None) => open = Some(i + 1),
            (')', Some(from)) => {
                let p: Option<Vec<f64>> = t[from..i].split(',').map(value).collect();
                v.push(p.filter(|p| p.len() >= 2)?);
                open = None;
                rest.push('§');
            }
            (_, None) => rest.push(c),
            _ => {}
        }
    }
    (open.is_none() && !v.is_empty()).then_some((v, rest.split_whitespace().collect::<Vec<_>>().join(" ")))
}

pub(super) fn tuple(v: &[f64]) -> String {
    format!("({})", v.iter().map(|x| number(tidy(*x))).collect::<Vec<_>>().join(", "))
}

pub(super) fn points(t: &str) -> Option<Answer> {
    let (v, rest) = tuples(t)?;
    let rest = rest.replace(" and ", " ").replace(" to ", " ").replace("§ with §", "§ §");
    let asked = v.iter().map(|p| tuple(p)).collect::<Vec<_>>();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let long = |a: &[f64]| dot(a, a).sqrt();
    if let [a] = &v[..] {
        if !matches!(rest.as_str(), "length of §" | "length §" | "norm of §" | "norm §" | "magnitude of §" | "size of §" | "|§|") {
            return None;
        }
        let l = long(a);
        return Some(told(format!("Length of {}", asked[0]), tidy(l), "Vector").form("Exactly", exactly(l)).form("Direction", tuple(&a.iter().map(|x| x / l).collect::<Vec<_>>())));
    }
    let [a, b] = &v[..] else { return None };
    if a.len() != b.len() {
        return None;
    }
    let both = format!("{} and {}", asked[0], asked[1]);
    let less: Vec<f64> = b.iter().zip(a).map(|(x, y)| x - y).collect();
    let name = rest.trim_end_matches(['§', ' ']).trim_end_matches(" of").trim_end_matches(" between").trim_end_matches(" through");
    let angle = (dot(a, b) / (long(a) * long(b))).clamp(-1.0, 1.0).acos();
    match name {
        "distance" | "midpoint" | "middle" | "slope" | "line" => {
            let mid: Vec<f64> = a.iter().zip(b).map(|(x, y)| (x + y) / 2.0).collect();
            let d = long(&less);
            let flat = a.len() == 2;
            let slope = if flat && less[0] != 0.0 { Some(less[1] / less[0]) } else { None };
            let line = slope.map_or_else(|| format!("x = {}", number(a[0])), |m| {
                let c = a[1] - m * a[0];
                let m = match exactly(m) {
                    m if m == "1" => "x".to_string(),
                    m if m == "−1" || m == "-1" => "−x".to_string(),
                    m if m == "0" => String::new(),
                    m if m.contains('/') => format!("({m})x"),
                    m => format!("{m}x"),
                };
                match (m.is_empty(), c) {
                    (true, c) => format!("y = {}", exactly(c)),
                    (_, 0.0) => format!("y = {m}"),
                    (_, c) => format!("y = {m} {} {}", if c < 0.0 { "−" } else { "+" }, exactly(c.abs())),
                }
            });
            let mut facts = vec![("Distance", exactly(d)), ("Midpoint", tuple(&mid))];
            if flat {
                facts.push(("Slope", slope.map_or("Upright".into(), exactly)));
                facts.push(("Line", line));
            }
            let want = match name {
                "distance" => 0,
                "slope" => 2,
                "line" => 3,
                _ => 1,
            };
            let got = facts.get(want)?.clone();
            let mut out = make(format!("{} of {both}", got.0), got.1, "Points");
            if want == 0 {
                out.result = number(tidy(d));
                out.copy = plain(tidy(d));
            }
            out.forms = facts.into_iter().filter(|f| f.0 != got.0 || want == 0 && f.1 != out.result).map(|f| (f.0.to_string(), f.1)).collect();
            Some(out)
        }
        "dot" | "dot product" | "§ ·" | "§ dot" | "§ *" => Some(told(format!("{} · {}", asked[0], asked[1]), tidy(dot(a, b)), "Dot product").form("Angle", format!("{}°", number(tidy(angle.to_degrees())))).form("At right angles", if dot(a, b).abs() < 1e-12 { "Yes" } else { "No" })),
        "cross" | "cross product" | "§ ×" | "§ x" | "§ cross" if a.len() == 3 => {
            let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            Some(make(format!("{} × {}", asked[0], asked[1]), tuple(&c), "Cross product").form("Length", number(tidy(long(&c)))))
        }
        "angle" => Some(make(format!("Angle between {both}"), format!("{}°", number(tidy(angle.to_degrees()))), "Vectors").form("Radians", number(tidy(angle)))),
        "§ +" => Some(make(format!("{} + {}", asked[0], asked[1]), tuple(&a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<_>>()), "Vectors")),
        "§ -" | "§ −" => Some(make(format!("{} − {}", asked[0], asked[1]), tuple(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>()), "Vectors")),
        _ => None,
    }
}
