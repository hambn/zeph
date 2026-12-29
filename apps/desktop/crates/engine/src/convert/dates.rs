//! Days: how far apart they are, and which one comes later.

use super::say;
use crate::maths::Answer;
use crate::maths::expr::number;
use crate::time::{self, Date, Local, MONTHS};

impl Date {
    /// 2026-12-23, 23.12.2026, 23 December 2026, December 23.
    pub fn parse(s: &str) -> Option<Date> {
        let today = Local::now().date;
        let t = s.trim().to_lowercase();
        match t.as_str() {
            "today" | "now" => return Some(today),
            "tomorrow" => return Some(Date::from_days(today.days() + 1)),
            "yesterday" => return Some(Date::from_days(today.days() - 1)),
            _ => {}
        }
        // Days people count to, in this year or the next.
        let feast = match t.trim_start_matches("the ").trim_end_matches(" day").trim_end_matches(" eve") {
            "christmas" | "xmas" => Some((12, if t.ends_with("eve") { 24 } else { 25 })),
            "new year" | "new years" | "new year's" => Some(if t.ends_with("eve") { (12, 31) } else { (1, 1) }),
            "halloween" => Some((10, 31)),
            "valentine" | "valentines" | "valentine's" => Some((2, 14)),
            _ => None,
        };
        let coming = |month: u32, day: u32| {
            let d = Date { year: today.year, month, day };
            if d.days() < today.days() { Date { year: today.year + 1, month, day } } else { d }
        };
        if let Some((m, d)) = feast {
            return Some(coming(m, d));
        }
        if let Some(w) = time::DAYS.iter().position(|d| t.trim_start_matches("next ").trim_start_matches("on ") == d.to_lowercase()) {
            let now = time::DAYS.iter().position(|d| *d == today.weekday())?;
            let ahead = (w + 7 - now) % 7;
            return Some(Date::from_days(today.days() + if ahead == 0 { 7 } else { ahead as i64 }));
        }
        let p: Vec<&str> = t.split([' ', '-', '/', '.', ',']).filter(|p| !p.is_empty() && *p != "of").collect();
        let n = |s: &str| s.trim_end_matches("st").trim_end_matches("nd").trim_end_matches("rd").trim_end_matches("th").parse::<i64>().ok();
        let month = |s: &str| MONTHS.iter().position(|m| s.len() >= 3 && m.to_lowercase().starts_with(s)).map(|m| m as i64 + 1);
        let (y, m, d) = match p[..] {
            [a, b, c] => match (month(a), month(b)) {
                (Some(m), _) => (n(c)?, m, n(b)?),
                (_, Some(m)) if a.len() == 4 => (n(a)?, m, n(c)?),
                (_, Some(m)) => (n(c)?, m, n(a)?),
                _ if a.len() == 4 => (n(a)?, n(b)?, n(c)?),
                _ => (n(c)?, n(b)?, n(a)?),
            },
            [a, b] => {
                let (m, d) = month(a).map(|m| (m, b)).or_else(|| month(b).map(|m| (m, a)))?;
                let d = n(d)?;
                if d > 1000 {
                    return Some(Date { year: d, month: m as u32, day: 1 });
                }
                return (1..=31).contains(&d).then(|| coming(m as u32, d as u32)).filter(Date::real);
            }
            _ => return None,
        };
        let d = Date { year: y, month: u32::try_from(m).ok()?, day: u32::try_from(d).ok()? };
        (d.real() && (1..10000).contains(&y)).then_some(d)
    }

    fn real(&self) -> bool {
        (1..=12).contains(&self.month) && (1..=31).contains(&self.day) && Date::from_days(self.days()).day == self.day
    }

    pub fn long(&self) -> String {
        format!("{}, {} {} {}", self.weekday(), self.day, MONTHS[self.month as usize - 1], self.year)
    }

    fn months(&self, n: i64) -> Date {
        let m = self.year * 12 + self.month as i64 - 1 + n;
        let mut d = Date { year: m.div_euclid(12), month: m.rem_euclid(12) as u32 + 1, day: self.day };
        while !d.real() {
            d.day -= 1;
        }
        d
    }
}

fn span(a: &Date, b: &Date, asked: String) -> Answer {
    let n = b.days() - a.days();
    let k = n.abs();
    let many = |n: i64, w: &str| format!("{} {w}{}", number(n as f64), if n == 1 { "" } else { "s" });
    let mut r = say(asked, if n == 0 { "Today".into() } else { many(k, "day") }, k.to_string(), "Dates");
    if k >= 7 {
        r.forms.push(("In weeks".into(), if k % 7 == 0 { many(k / 7, "week") } else { format!("{}, {}", many(k / 7, "week"), many(k % 7, "day")) }));
    }
    let (lo, hi) = if n < 0 { (b, a) } else { (a, b) };
    let mut m = (hi.year - lo.year) * 12 + hi.month as i64 - lo.month as i64;
    if lo.months(m).days() > hi.days() {
        m -= 1;
    }
    if m > 0 {
        let d = hi.days() - lo.months(m).days();
        let mut p = Vec::new();
        for (v, w) in [(m / 12, "year"), (m % 12, "month"), (d, "day")] {
            if v > 0 {
                p.push(many(v, w));
            }
        }
        r.forms.push(("In months".into(), p.join(", ")));
    }
    // Working days, counting the last one.
    let work = if k < 20000 { (lo.days() + 1..=hi.days()).filter(|d| !matches!(Date::from_days(*d).weekday(), "Saturday" | "Sunday")).count() } else { 0 };
    if work > 0 {
        r.forms.push(("Weekdays".into(), number(work as f64)));
    }
    r.forms.push(("From".into(), a.long()));
    r.forms.push(("To".into(), b.long()));
    r
}

pub fn dates(text: &str) -> Option<Answer> {
    let t = text.trim().trim_end_matches('?').to_lowercase();
    let t = t.trim_start_matches("how many ").trim_start_matches("how long ");
    let today = Local::now().date;
    if let Some(r) = t.strip_prefix("days until ").or_else(|| t.strip_prefix("days to ")).or_else(|| t.strip_prefix("until ")).or_else(|| t.strip_prefix("days till ")) {
        let d = Date::parse(r)?;
        return Some(span(&today, &d, format!("Until {}", d.long())));
    }
    if let Some(r) = t.strip_prefix("days since ").or_else(|| t.strip_prefix("since ")) {
        let mut d = Date::parse(r)?;
        // A day without its year is the last one there was.
        if d.days() > today.days() {
            d = d.months(-12);
        }
        return Some(span(&d, &today, format!("Since {}", d.long())));
    }
    if let Some((a, b)) = t.strip_prefix("days between ").or_else(|| t.strip_prefix("between ")).and_then(|r| r.split_once(" and ")).or_else(|| t.strip_prefix("days from ").and_then(|r| r.split_once(" to "))) {
        let (a, b) = (Date::parse(a)?, Date::parse(b)?);
        return Some(span(&a, &b, format!("{} to {}", a.long(), b.long())));
    }
    // "today + 45 days", "45 days from now", "3 weeks ago", "2 months after 1 May 2027"
    let (start, off, sign) = if let Some(r) = t.strip_suffix(" ago") {
        (today, r.to_string(), -1)
    } else if let Some((o, d)) = [" from ", " after "].iter().find_map(|w| t.split_once(w)) {
        (Date::parse(d)?, o.to_string(), 1)
    } else if let Some((o, d)) = t.split_once(" before ") {
        (Date::parse(d)?, o.to_string(), -1)
    } else if let Some(r) = t.strip_prefix("in ") {
        (today, r.to_string(), 1)
    } else if let Some((d, o)) = t.split_once(" + ").or_else(|| t.split_once(" plus ")) {
        (Date::parse(d)?, o.to_string(), 1)
    } else if let Some((d, o)) = t.split_once(" - ").or_else(|| t.split_once(" minus ")) {
        (Date::parse(d)?, o.to_string(), -1)
    } else {
        return None;
    };
    let (n, w) = off.trim().split_once(' ')?;
    let n = if n == "a" || n == "one" { 1 } else { n.parse::<i64>().ok().filter(|n| n.abs() < 1_000_000)? } * sign;
    let d = match w.trim_end_matches('s') {
        "day" => Date::from_days(start.days() + n),
        "week" => Date::from_days(start.days() + n * 7),
        "month" => start.months(n),
        "year" => start.months(n.checked_mul(12)?),
        _ => return None,
    };
    if !(1..10000).contains(&d.year) {
        return None;
    }
    let iso = format!("{:04}-{:02}-{:02}", d.year, d.month, d.day);
    let mut a = say(text.trim().into(), d.long(), iso.clone(), "Dates");
    a.forms.push(("Short".into(), iso));
    let k = d.days() - today.days();
    if start.days() != today.days() && k != 0 {
        a.forms.push(("From today".into(), if k > 0 { format!("in {} days", number(k as f64)) } else { format!("{} days ago", number(-k as f64)) }));
    }
    Some(a)
}
