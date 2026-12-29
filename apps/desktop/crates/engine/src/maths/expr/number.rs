//! Writing numbers: fractions, powers, and as many digits as are true.

/// A short fraction with this value, if there is one.
pub fn fraction(v: f64) -> Option<(f64, f64)> {
    if !v.is_finite() || v.abs() > 1e12 {
        return None;
    }
    let (mut h, mut k, mut h1, mut k1) = (1.0, 0.0, 0.0, 1.0);
    let mut x = v.abs();
    for _ in 0..24 {
        let a = x.floor();
        (h, h1) = (a * h + h1, h);
        (k, k1) = (a * k + k1, k);
        if k > 20000.0 {
            return None;
        }
        if (v.abs() - h / k).abs() <= 1e-13 * v.abs().max(1.0) {
            return Some((if v < 0.0 { -h } else { h }, k));
        }
        x = 1.0 / (x - a);
    }
    None
}

pub fn raised(n: i64) -> String {
    n.to_string().chars().map(|c| if c == '-' { '⁻' } else { ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][c as usize - 48] }).collect()
}

/// To 14 digits, which is where floating point stops telling the truth.
pub fn plain(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "∞" } else { "−∞" }.into();
    }
    if v.fract() == 0.0 && v.abs() < 9e15 {
        return format!("{v:.0}");
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-6..15).contains(&mag) {
        let s = format!("{v:.11e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        return if e == "0" { m.into() } else { format!("{m}e{e}") };
    }
    let s = format!("{v:.*}", (13 - mag).max(0) as usize);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// For reading: thousands apart, powers of ten raised.
pub fn number(v: f64) -> String {
    pretty(&plain(v))
}

pub fn pretty(p: &str) -> String {
    if let Some((m, e)) = p.split_once('e') {
        return format!("{} × 10{}", m.replace('-', "−"), raised(e.parse().unwrap_or(0)));
    }
    let (sign, p) = p.strip_prefix('-').map_or(("", p), |r| ("−", r));
    let (whole, rest) = p.find('.').map_or((p, ""), |i| p.split_at(i));
    let mut out = String::from(sign);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && whole.len() > 4 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out + rest
}
