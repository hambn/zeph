//! Areas, volumes and sides.

use super::{tidy, told};
use crate::maths::{Answer, make, value};
use crate::maths::expr::{fraction, number, plain};

pub(super) fn shape(t: &str) -> Option<Answer> {
    use std::f64::consts::PI;
    let asks = ["area of ", "volume of ", "surface of ", "perimeter of ", "circumference of ", "diagonal of ", "hypotenuse of "];
    let ask = asks.iter().find(|p| t.starts_with(**p)).map(|p| p.trim_end_matches(" of "));
    let rest = ask.map_or(t, |a| t[a.len() + 4..].trim());
    let rest = ["a ", "an "].iter().find_map(|p| rest.strip_prefix(p)).unwrap_or(rest);
    let (name, rest) = rest.split_once(' ')?;
    let (mut v, mut diameter) = (Vec::new(), false);
    for w in rest.split([' ', ',']).filter(|w| !w.is_empty()) {
        match w {
            "radius" | "r" | "height" | "h" | "side" | "sides" | "with" | "of" | "and" | "by" | "x" | "×" | "=" | "a" | "length" | "width" => {}
            "diameter" | "d" => diameter = true,
            w => v.push(value(w.trim_start_matches(['r', 'h', 'd', '=']))?),
        }
    }
    if v.iter().any(|x| *x <= 0.0) {
        return None;
    }
    let r = v.first().copied()? / if diameter { 2.0 } else { 1.0 };
    let square = |x: f64| x * x;
    let facts: Vec<(&str, f64)> = match (name, &v[..]) {
        ("circle", [_]) => vec![("area", PI * r * r), ("circumference", 2.0 * PI * r), ("radius", r), ("diameter", 2.0 * r)],
        ("sphere" | "ball", [_]) => vec![("volume", 4.0 / 3.0 * PI * r.powi(3)), ("surface", 4.0 * PI * r * r), ("radius", r), ("diameter", 2.0 * r)],
        ("square", [a]) => vec![("area", a * a), ("perimeter", 4.0 * a), ("diagonal", a * 2f64.sqrt())],
        ("cube", [a]) => vec![("volume", a.powi(3)), ("surface", 6.0 * a * a), ("diagonal", a * 3f64.sqrt())],
        ("rectangle" | "rect", [a, b]) => vec![("area", a * b), ("perimeter", 2.0 * (a + b)), ("diagonal", a.hypot(*b))],
        ("box" | "cuboid", [a, b, c]) => vec![("volume", a * b * c), ("surface", 2.0 * (a * b + b * c + a * c)), ("diagonal", (a * a + b * b + c * c).sqrt())],
        ("cylinder", [_, h]) => vec![("volume", PI * r * r * h), ("surface", 2.0 * PI * r * (r + h)), ("side", 2.0 * PI * r * h)],
        ("cone", [_, h]) => vec![("volume", PI * r * r * h / 3.0), ("surface", PI * r * (r + r.hypot(*h))), ("slant", r.hypot(*h))],
        ("pyramid", [a, h]) => vec![("volume", a * a * h / 3.0), ("surface", a * a + 2.0 * a * (a / 2.0).hypot(*h)), ("slant", (a / 2.0).hypot(*h))],
        ("ellipse", [a, b]) => {
            let h = square(a - b) / square(a + b);
            vec![("area", PI * a * b), ("circumference", PI * (a + b) * (1.0 + 3.0 * h / (10.0 + (4.0 - 3.0 * h).sqrt())))]
        }
        ("trapezoid" | "trapezium", [a, b, h]) => vec![("area", (a + b) / 2.0 * h), ("middle line", (a + b) / 2.0)],
        ("polygon", [n, a]) if *n >= 3.0 && n.fract() == 0.0 => vec![("area", n * a * a / (4.0 * (PI / n).tan())), ("perimeter", n * a), ("angle", 180.0 - 360.0 / n)],
        ("triangle", [a, b]) if ask == Some("area") => vec![("area", a * b / 2.0)],
        ("triangle", [a, b]) => vec![("hypotenuse", a.hypot(*b)), ("area", a * b / 2.0), ("perimeter", a + b + a.hypot(*b))],
        ("triangle", [a, b, c]) => {
            if a + b <= *c || a + c <= *b || b + c <= *a {
                return Some(make(t, "No triangle has these sides", "Shape"));
            }
            let s = (a + b + c) / 2.0;
            let angle = |x: f64, y: f64, z: f64| ((y * y + z * z - x * x) / (2.0 * y * z)).acos().to_degrees();
            let (x, y, z) = (angle(*a, *b, *c), angle(*b, *a, *c), angle(*c, *a, *b));
            let mut out = make(t, number(tidy((s * (s - a) * (s - b) * (s - c)).sqrt())), "Area");
            out.copy = plain(tidy((s * (s - a) * (s - b) * (s - c)).sqrt()));
            let big = x.max(y).max(z);
            let sort = if (big - 90.0).abs() < 1e-9 { "Right-angled" } else if a == b && b == c { "Equilateral" } else if a == b || b == c || a == c { "Isosceles" } else if big > 90.0 { "Obtuse" } else { "Acute" };
            let deg = |v: f64| format!("{}°", number((v * 100.0).round() / 100.0));
            return Some(out.form("Kind", sort).form("Perimeter", number(a + b + c)).form("Angles", format!("{}, {}, {}", deg(x), deg(y), deg(z))));
        }
        _ => return None,
    };
    let at = ask.map_or(Some(0), |a| facts.iter().position(|f| f.0 == a || (a == "perimeter" && f.0 == "circumference") || (a == "area" && f.0 == "surface")))?;
    let mut a = told(t, tidy(facts[at].1), "Shape");
    let name = |s: &str| s[..1].to_uppercase() + &s[1..];
    let of_pi = fraction(facts[at].1 / PI).filter(|f| f.1 < 100.0 && !matches!(facts[at].0, "radius" | "diameter")).map(|(p, q)| format!("{}π{}", if p == 1.0 { String::new() } else { number(p) }, if q == 1.0 { String::new() } else { format!("/{}", number(q)) }));
    if let Some(e) = of_pi {
        a = a.form("Exactly", e);
    }
    a = a.form("This is the", name(facts[at].0));
    for (i, f) in facts.iter().enumerate().filter(|f| f.0 != at) {
        let _ = i;
        a = a.form(&name(f.0), format!("{}{}", number(tidy(f.1)), if f.0 == "angle" { "°" } else { "" }));
    }
    Some(a)
}
