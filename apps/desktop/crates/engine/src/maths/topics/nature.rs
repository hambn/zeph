//! The nature of numbers: primes, divisors, bases.

use super::{after, sides, tidy, told};
use crate::maths::{Answer, factors_text, make, primes, roman, value};
use crate::maths::expr::{fraction, number, pretty};

fn is_prime(n: u64) -> bool {
    n > 1 && (n < 4 || !n.is_multiple_of(2) && (3..).step_by(2).take_while(|d| d * d <= n).all(|d| !n.is_multiple_of(d)))
}

pub(super) fn whole(t: &str, most: f64) -> Option<u64> {
    value(t).filter(|v| v.fract() == 0.0 && *v >= 0.0 && *v <= most).map(|v| v as u64)
}

fn in_base(mut n: u64, base: u64) -> String {
    let mut d = Vec::new();
    while n > 0 || d.is_empty() {
        d.push(char::from_digit((n % base) as u32, base as u32).unwrap_or('?'));
        n /= base;
    }
    d.iter().rev().collect::<String>().to_uppercase()
}

pub(super) fn nature(t: &str) -> Option<Answer> {
    if let Some((n, base)) = sides(t, &[" in base ", " to base "]) {
        let (n, b) = (whole(&n, 9e15)?, whole(&base, 36.0).filter(|b| *b >= 2)?);
        return Some(make(format!("{} in base {b}", number(n as f64)), in_base(n, b), "Number"));
    }
    if let Some(n) = [" in binary", " in hex", " in hexadecimal", " in octal", " in roman", " in roman numerals", " to binary", " to hex", " to octal", " to roman", " in decimal"].iter().find_map(|w| t.strip_suffix(w).map(|n| (n, &w[4..]))) {
        let (v, how) = (whole(n.0, 9e15)?, n.1);
        let r = match how.split(' ').next()? {
            "binary" => in_base(v, 2),
            "octal" => in_base(v, 8),
            "decimal" => v.to_string(),
            "roman" => roman(u32::try_from(v).ok().filter(|v| (1..4000).contains(v))?),
            _ => in_base(v, 16),
        };
        return Some(make(format!("{} in {how}", n.0), r, "Number"));
    }
    if let Some(r) = after(t, &["roman "]).filter(|r| r.chars().all(|c| "ivxlcdm".contains(c))) {
        let v: Vec<i64> = r.chars().map(|c| match c { 'i' => 1, 'v' => 5, 'x' => 10, 'l' => 50, 'c' => 100, 'd' => 500, _ => 1000 }).collect();
        let sum: i64 = v.iter().enumerate().map(|(i, x)| if v.get(i + 1).is_some_and(|n| n > x) { -x } else { *x }).sum();
        return Some(told(r.to_uppercase(), sum as f64, "Number"));
    }
    if let Some(n) = after(t, &["next prime after ", "next prime ", "prime after "]) {
        let n = whole(n, 1e12)?;
        let p = (n + 1..).find(|p| is_prime(*p))?;
        return Some(told(format!("First prime after {}", number(n as f64)), p as f64, "Primes").form("Further by", number((p - n) as f64)));
    }
    if let Some(n) = after(t, &["previous prime before ", "previous prime ", "prime before "]) {
        let n = whole(n, 1e12)?;
        let p = (2..n).rev().find(|p| is_prime(*p))?;
        return Some(told(format!("Last prime before {}", number(n as f64)), p as f64, "Primes"));
    }
    if let Some(n) = t.strip_suffix(" prime").and_then(|n| ["st", "nd", "rd", "th"].iter().find_map(|e| n.strip_suffix(e))).and_then(|n| n.parse::<usize>().ok()) {
        if n == 0 || n > 200_000 {
            return None;
        }
        let far = (n.max(6) as f64 * ((n.max(6) as f64).ln() + (n.max(6) as f64).ln().ln()) + 10.0) as usize;
        return Some(told(t, *sieve(far).get(n - 1)? as f64, "Primes"));
    }
    if let Some(r) = after(t, &["primes "]) {
        let (a, b) = match after(r, &["up to ", "below ", "under ", "to "]) {
            Some(b) => (0, whole(b, 5_000_000.0)?),
            None => {
                let (a, b) = sides(after(r, &["between ", "from "])?, &[" and ", " to "])?;
                (whole(&a, 5_000_000.0)?, whole(&b, 5_000_000.0)?)
            }
        };
        let v: Vec<usize> = sieve(b as usize).into_iter().filter(|p| *p as u64 >= a).collect();
        let few = v.iter().take(60).map(|p| p.to_string()).collect::<Vec<_>>().join(", ");
        return Some(make(t, format!("{} primes", number(v.len() as f64)), "Primes").form(if v.len() > 60 { "The first 60" } else { "They are" }, few));
    }
    if let Some(n) = after(t, &["divisors of ", "divisors "]) {
        let n = whole(n, 1e12).filter(|n| *n > 0)?;
        let mut v: Vec<u64> = (1..).take_while(|d| d * d <= n).filter(|d| n.is_multiple_of(*d)).flat_map(|d| [d, n / d]).collect();
        v.sort_unstable();
        v.dedup();
        let sum: u64 = v.iter().sum();
        let a = make(format!("Divisors of {}", number(n as f64)), v.iter().take(80).map(|d| d.to_string()).collect::<Vec<_>>().join(", "), "Divisors");
        return Some(a.form("How many", number(v.len() as f64)).form("Their sum", number(sum as f64)).form("Factors", factors_text(&primes(n))).form("Perfect", if sum == 2 * n { "Yes" } else { "No" }));
    }
    if let Some(n) = after(t, &["fibonacci ", "fib "]) {
        let n = whole(n, 186.0)?;
        let (mut a, mut b) = (0u128, 1u128);
        for _ in 0..n {
            (a, b) = (b, a.saturating_add(b));
        }
        let mut r = make(format!("Fibonacci number {n}"), pretty(&a.to_string()), "Sequence");
        r.copy = a.to_string();
        return Some(r.form("The next one", pretty(&b.to_string())));
    }
    if let Some((a, b)) = after(t, &["ratio of ", "ratio "]).and_then(|r| sides(r, &[":", " to ", " and ", " x "])) {
        let (a, b) = (value(&a)?, value(&b)?);
        let (p, q) = fraction(a / b)?;
        return Some(make(format!("{} : {}", number(a), number(b)), format!("{} : {}", number(p), number(q)), "Ratio").form("To one", format!("{} : 1", number(tidy(a / b)))).form("As a share", format!("{}% and {}%", number(tidy((a / (a + b) * 1e4).round() / 100.0)), number(tidy((b / (a + b) * 1e4).round() / 100.0)))));
    }
    if let Some(v) = [" as a fraction", " as fraction", " to fraction", " in fractions"].iter().find_map(|w| t.strip_suffix(w)).and_then(value) {
        let (p, q) = fraction(v)?;
        return Some(make(number(v), if q == 1.0 { number(p) } else { format!("{}/{}", number(p), number(q)) }, "Fraction").form("Percent", format!("{}%", number(tidy(v * 100.0)))));
    }
    None
}

fn sieve(most: usize) -> Vec<usize> {
    let mut out = vec![true; most + 1];
    let mut v = Vec::new();
    for i in 2..=most {
        if out[i] {
            v.push(i);
            for k in (i * i..=most).step_by(i) {
                out[k] = false;
            }
        }
    }
    v
}
