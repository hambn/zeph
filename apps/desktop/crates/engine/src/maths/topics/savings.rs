//! Money over time: loans, interest, tips and changes.

use super::{sides, tidy};
use crate::maths::{Answer, make, value};
use crate::maths::expr::{number, plain};

pub(super) fn money(t: &str) -> Option<Answer> {
    let (what, rest) = t.split_once(' ')?;
    if what == "change" || t.starts_with("percent change") || t.starts_with("percentage change") {
        let (a, b) = sides(t.split_once("from ")?.1, &[" to "])?;
        let (a, b) = (value(&a)?, value(&b)?);
        if a == 0.0 {
            return None;
        }
        let p = tidy((b - a) / a.abs() * 100.0);
        return Some(make(format!("Change from {} to {}", number(a), number(b)), format!("{}{}%", if p > 0.0 { "+" } else { "" }, number(p)), "Change").form("Difference", number(tidy(b - a))).form("Times", number(tidy(b / a))).form("And back", format!("{}%", number(tidy((a - b) / b * 100.0)))));
    }
    if !matches!(what, "loan" | "mortgage" | "invest" | "interest" | "save" | "savings" | "tip") {
        return None;
    }
    let (mut amount, mut rate, mut months, mut people) = (None, None, None, 1.0);
    let words: Vec<&str> = rest.split_whitespace().collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i].trim_end_matches(',');
        let next = words.get(i + 1).copied().unwrap_or("");
        if let Some(p) = w.strip_suffix('%') {
            rate = Some(value(p)?);
        } else if let Some(v) = value(&w.replace(',', "")) {
            let before = if i > 0 { words[i - 1] } else { "" };
            match next {
                "years" | "year" | "y" | "yr" => (months, i) = (Some(v * 12.0), i + 1),
                "months" | "month" => (months, i) = (Some(v), i + 1),
                "people" | "ways" => (people, i) = (v, i + 1),
                "%" | "percent" => (rate, i) = (Some(v), i + 1),
                _ if matches!(before, "split" | "between" | "among") => people = v,
                _ if amount.is_none() => amount = Some(v),
                _ => return None,
            }
        } else if !matches!(w, "at" | "for" | "over" | "a" | "per" | "month" | "on" | "of" | "split" | "between" | "among" | "by" | "in" | "each" | "monthly" | "with" | "and" | "to") {
            return None;
        }
        i += 1;
    }
    let (p, rate) = (amount?, rate?);
    let two = |v: f64| {
        let s = number((v * 100.0).round() / 100.0);
        match s.split_once('.') {
            Some((_, d)) if d.len() == 1 => s + "0",
            _ => s,
        }
    };
    let whole = |v: f64| plain((v * 100.0).round() / 100.0);
    if what == "tip" {
        let tip = p * rate / 100.0;
        if people < 1.0 {
            return None;
        }
        let mut a = make(format!("{}% on {}", number(rate), number(p)), two(p + tip), "With the tip").form("Tip", two(tip));
        a.copy = whole(p + tip);
        return Some(if people > 1.0 { a.form("Each", two((p + tip) / people)).form("People", number(people)) } else { a });
    }
    let n = months.filter(|m| *m > 0.0 && *m <= 1200.0)?;
    let r = rate / 1200.0;
    let time = if n % 12.0 == 0.0 { format!("{} years", number(n / 12.0)) } else { format!("{} months", number(n)) };
    let asked = |w: &str| format!("{w} {}, {}% a year, {time}", number(p), number(rate));
    let grown = (1.0 + r).powf(n);
    match what {
        "loan" | "mortgage" => {
            let pay = if r == 0.0 { p / n } else { p * r * grown / (grown - 1.0) };
            let mut a = make(asked("Borrow"), format!("{} a month", two(pay)), "Loan").form("Paid in all", two(pay * n)).form("Of that interest", two(pay * n - p)).form("Payments", number(n)).form("First month’s interest", two(p * r));
            a.copy = whole(pay);
            Some(a)
        }
        "save" | "savings" => {
            let end = if r == 0.0 { p * n } else { p * (grown - 1.0) / r };
            let mut a = make(asked("Every month"), two(end), "Savings").form("Put in", two(p * n)).form("Grown by", two(end - p * n));
            a.copy = whole(end);
            Some(a)
        }
        _ => {
            let end = p * (1.0 + rate / 100.0).powf(n / 12.0);
            let mut a = make(asked("Put away"), two(end), "Interest").form("Grown by", two(end - p)).form("Added every month", two(p * grown));
            if rate > 0.0 {
                a = a.form("Doubles in", format!("{} years", number((2f64.ln() / (1.0 + rate / 100.0).ln() * 10.0).round() / 10.0)));
            }
            a.copy = whole(end);
            Some(a)
        }
    }
}
