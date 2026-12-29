//! Maths beyond sums: lists of numbers, matrices, complex numbers, shapes,
//! points, money over time, and the nature of numbers.

mod complex;
mod functions;
mod grid;
mod lists;
mod nature;
mod points;
mod savings;
mod shapes;
pub use complex::complex;

use crate::maths::{Answer, make};
use crate::maths::expr::{number, plain};
use functions::{function, inequality};
use lists::list;
use nature::nature;
use points::points;
use savings::money;
use shapes::shape;

/// An answer to a question that is not one sum. The text is in small letters.
pub fn answer(t: &str) -> Option<Answer> {
    if t.len() > 1000 {
        return None;
    }
    let t = ["what is the ", "what is ", "what's the ", "what's ", "calculate the ", "calculate ", "the "].iter().find_map(|p| t.strip_prefix(p)).unwrap_or(t).trim();
    if t.contains('[') {
        return grid::answer(t);
    }
    if t.contains(['<', '>', '≤', '≥']) && !t.contains("<<") && !t.contains(">>") {
        return inequality(t);
    }
    list(t).or_else(|| shape(t)).or_else(|| points(t)).or_else(|| money(t)).or_else(|| nature(t)).or_else(|| function(t))
}

fn after<'a>(t: &'a str, starts: &[&str]) -> Option<&'a str> {
    starts.iter().find_map(|p| t.strip_prefix(p)).map(str::trim)
}

fn sides(t: &str, by: &[&str]) -> Option<(String, String)> {
    by.iter().find_map(|w| t.split_once(w)).map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
}

/// An answer that is a number.
fn told(asked: impl Into<String>, v: f64, kind: &'static str) -> Answer {
    let mut a = make(asked, number(v), kind);
    a.copy = plain(v);
    a
}

/// Without what floating point adds at the end.
fn tidy(v: f64) -> f64 {
    let r = (v * 1e10).round() / 1e10;
    if r == 0.0 { 0.0 } else if (v - r).abs() < 1e-11 * v.abs().max(1.0) { r } else { v }
}

#[cfg(test)]
mod tests {
    use crate::maths::{answer, looks};
    #[test]
    fn answers() {
        let mut wrong = Vec::new();
        for (q, want) in [
            ("mean of 2, 4, 9", "5"), ("median of 1 2 3 10", "2.5"), ("stats 2, 4, 4, 4, 5, 5, 7, 9", "5"), ("standard deviation of 2, 4, 4, 4, 5, 5, 7, 9", "2"), ("mode of 1 2 2 3", "2"), ("sum of 1, 2 and 3", "6"),
            ("circle radius 1", "3.1415926536"), ("volume of a sphere 3", "113.0973355292"), ("triangle 3 4 5", "6"), ("triangle 1 1 5", "No triangle has these sides"), ("diagonal of a square 1", "1.4142135623731"), ("box 2 3 4", "24"),
            ("distance (1,2) (4,6)", "5"), ("line through (0,1) and (2,5)", "y = 2x + 1"), ("dot (1,2,3) (4,5,6)", "32"), ("(1,0,0) x (0,1,0)", "(0, 0, 1)"), ("angle between (1,0) and (0,1)", "90°"), ("length of (3,4)", "5"),
            ("loan 200000 at 6% for 30 years", "1199.10 a month"), ("interest 1000 5% 10 years", "1628.89"), ("tip 15% on 80 split 4", "92"), ("change from 80 to 100", "+25%"), ("save 100 a month 0% 2 years", "2400"),
            ("next prime after 100", "101"), ("100th prime", "541"), ("primes up to 20", "8 primes"), ("divisors of 12", "1, 2, 3, 4, 6, 12"), ("fibonacci 50", "12,586,269,025"), ("255 in base 16", "FF"), ("42 in binary", "101010"), ("1994 in roman", "MCMXCIV"), ("roman MCMXCIV", "1994"), ("ratio 1920:1080", "16 : 9"), ("0.375 as a fraction", "3/8"),
            ("taylor sin(x) to 5", "x⁵/120 − x³/6 + x"), ("tangent to x^2 at 3", "y = 6x − 9"), ("area between x^2 and x", "0.16666666666667"), ("minimum of x^2 - 4x", "(2, −4)"), ("table x^2 from 1 to 3", "3 values"),
            ("x^2 < 4", "−2 < x < 2"), ("x^2 >= 4", "x ≤ −2 or x ≥ 2"), ("1/x > 0", "x > 0"), ("x^2 + 1 < 0", "Never"), ("2x + 1 > 5", "x > 2"), ("3 < 5", "True"), ("x^2 <= 0", "x = 0"), ("x^2 >= 0", "Every x"),
            ("(2 + 3i) * (1 - i)", "5 + i"), ("sqrt(-4)", "2i"), ("e^(i pi)", "−1"), ("i^2", "−1"), ("abs(3 + 4i)", "5"),
            ("det [1, 2; 3, 4]", "−2"), ("[1, 2; 3, 4] * [5; 6]", "17\n39"), ("inverse of [2, 0; 0, 4]", "1/2\u{2003}0\n0\u{2003}1/4"), ("[1 2; 3 4]^2", "7\u{2003}10\n15\u{2003}22"), ("eigenvalues of [2, 0; 0, 3]", "2, 3"), ("[[1,2],[3,4]]'", "1\u{2003}3\n2\u{2003}4"), ("rank [1,2;2,4]", "1"), ("inverse [1,2;2,4]", "It has no inverse"),
        ] {
            let got = answer(q, 0.0).map(|a| a.result);
            if got.as_deref() != Some(want) {
                wrong.push(format!("{q}: {got:?}, not {want}"));
            } else if !looks(q) {
                wrong.push(format!("{q}: not seen as maths"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        for s in ["circle of friends", "table tennis", "box", "square enix", "tip of the day", "save file", "mean girls", "stats", "ratio", "a > b", "cube 2 hermes", "change password", "i", "[draft] plan"] {
            assert!(!looks(s) || answer(s, 0.0).is_none(), "{s}");
        }
    }
}
