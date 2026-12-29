//! Lists of numbers: their mean, spread and the like.

use super::{after, tidy};
use crate::maths::{Answer, make, value};
use crate::maths::expr::number;

pub(super) fn numbers(t: &str) -> Option<Vec<f64>> {
    let t = t.trim().trim_start_matches('(').trim_end_matches(')').replace(" and ", ",");
    let v: Vec<&str> = if t.contains([',', ';']) { t.split([',', ';']).collect() } else { t.split_whitespace().collect() };
    v.into_iter().map(str::trim).filter(|w| !w.is_empty()).map(value).collect()
}

fn middle(v: &[f64]) -> f64 {
    let n = v.len();
    if n == 0 { f64::NAN } else if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 }
}

pub(super) fn list(t: &str) -> Option<Answer> {
    const ASKS: [(&str, &[&str]); 11] = [
        ("Mean", &["mean of ", "average of ", "avg of "]),
        ("Median", &["median of "]),
        ("Most common", &["mode of ", "most common of "]),
        ("Standard deviation", &["standard deviation of ", "stdev of ", "std of ", "deviation of "]),
        ("Variance", &["variance of "]),
        ("Range", &["range of "]),
        ("Smallest", &["smallest of ", "minimum of ", "min of ", "lowest of "]),
        ("Largest", &["largest of ", "maximum of ", "max of ", "highest of "]),
        ("Sum", &["sum of ", "total of "]),
        ("Sorted", &["sort "]),
        ("Mean", &["statistics of ", "statistics ", "stats of ", "stats "]),
    ];
    let (want, rest) = ASKS.iter().find_map(|(n, p)| after(t, p).map(|r| (*n, r)))?;
    let v = numbers(rest)?;
    if v.len() < 2 {
        return None;
    }
    let n = v.len() as f64;
    let mut s = v.clone();
    s.sort_by(f64::total_cmp);
    let sum: f64 = v.iter().sum();
    let mean = sum / n;
    let off: f64 = v.iter().map(|x| (x - mean).powi(2)).sum();
    let most = s.iter().map(|x| s.iter().filter(|y| *y == x).count()).max().unwrap_or(1);
    let mut common: Vec<f64> = s.iter().copied().filter(|x| s.iter().filter(|y| *y == x).count() == most).collect();
    common.dedup();
    let many = |v: &[f64]| v.iter().map(|x| number(*x)).collect::<Vec<_>>().join(", ");
    let half = s.len() / 2;
    let quarters = (middle(&s[..half]), middle(&s[s.len() - half..]));
    let facts = [
        ("Mean", number(tidy(mean))),
        ("Median", number(tidy(middle(&s)))),
        ("Most common", if most == 1 { "Each comes once".into() } else { many(&common) }),
        ("Sum", number(tidy(sum))),
        ("Count", number(n)),
        ("Smallest", number(s[0])),
        ("Largest", number(s[s.len() - 1])),
        ("Range", number(tidy(s[s.len() - 1] - s[0]))),
        ("Quartiles", format!("{} and {}", number(tidy(quarters.0)), number(tidy(quarters.1)))),
        ("Standard deviation", number(tidy((off / n).sqrt()))),
        ("Of a sample", number(tidy((off / (n - 1.0)).sqrt()))),
        ("Variance", number(tidy(off / n))),
        ("Sorted", many(&s)),
    ];
    let result = facts.iter().find(|f| f.0 == want).map(|f| f.1.clone())?;
    let mut a = make(format!("{want} of {}", many(&v)), result, "Statistics");
    if want != "Sorted" && want != "Most common" {
        a.copy = a.copy.replace(',', "");
    }
    a.forms = facts.into_iter().filter(|f| f.0 != want).map(|f| (f.0.into(), f.1)).collect();
    Some(a)
}
