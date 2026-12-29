//! Dates and time zones.

use crate::os::zones;
pub use crate::os::zones::here;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A zone's changes of offset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zone {
    /// When each begins, its offset from UTC in seconds, and its short name.
    pub(crate) changes: Vec<(i64, i32, String)>,
    /// For what comes after the last one: "CET-1CEST,M3.5.0,M10.5.0/3".
    pub(crate) rule: String,
}

impl Zone {
    /// The one of this computer.
    pub fn local() -> Zone {
        zones::local().unwrap_or_default()
    }

    pub fn named(name: &str) -> Option<Zone> {
        zones::named(name)
    }

    /// Offset from UTC and the zone's short name at a moment.
    pub fn at(&self, t: i64) -> (i32, String) {
        let last = self.changes.last();
        if last.is_none_or(|l| t >= l.0) {
            if let Some(r) = self.by_rule(t) {
                return r;
            }
        }
        self.changes.iter().rev().find(|c| c.0 <= t).map_or((0, "UTC".into()), |c| (c.1, c.2.clone()))
    }

    /// The rule for years past the table.
    fn by_rule(&self, t: i64) -> Option<(i32, String)> {
        let mut p = self.rule.split(',');
        let head = p.next()?;
        let (n1, rest) = zone_name(head)?;
        let (o1, rest) = offset(rest)?;
        if rest.is_empty() {
            return Some((-o1, n1));
        }
        let (n2, rest) = zone_name(rest)?;
        let o2 = if rest.is_empty() { o1 - 3600 } else { offset(rest)?.0 };
        let year = Date::from_days((t - o1 as i64).div_euclid(86400)).year;
        let start = rule_moment(p.next()?, year)? + o1 as i64;
        let end = rule_moment(p.next()?, year)? + o2 as i64;
        let summer = if start < end { (start..end).contains(&t) } else { !(end..start).contains(&t) };
        Some(if summer { (-o2, n2) } else { (-o1, n1) })
    }
}

fn zone_name(s: &str) -> Option<(String, &str)> {
    if let Some(r) = s.strip_prefix('<') {
        let (n, r) = r.split_once('>')?;
        return Some((n.into(), r));
    }
    let e = s.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(s.len());
    (e > 0).then(|| (s[..e].into(), &s[e..]))
}

fn offset(s: &str) -> Option<(i32, &str)> {
    let e = s.find(|c: char| c.is_ascii_alphabetic() || c == '<' || c == ',').unwrap_or(s.len());
    let (neg, body) = s[..e].strip_prefix('-').map_or((false, s[..e].trim_start_matches('+')), |b| (true, b));
    let mut v = 0;
    for (i, p) in body.split(':').enumerate() {
        v += p.parse::<i32>().ok()? * [3600, 60, 1][i.min(2)];
    }
    Some((if neg { -v } else { v }, &s[e..]))
}

fn rule_moment(s: &str, year: i64) -> Option<i64> {
    let (d, t) = s.split_once('/').unwrap_or((s, "2"));
    let secs = offset(t)?.0 as i64;
    if let Some(m) = d.strip_prefix('M') {
        let v: Vec<i64> = m.split('.').filter_map(|x| x.parse().ok()).collect();
        let [month, week, day] = v[..] else { return None };
        let first = Date { year, month: month as u32, day: 1 }.days();
        let shift = (day - (first + 4)).rem_euclid(7);
        let mut at = first + shift + (week - 1) * 7;
        while Date::from_days(at).month != month as u32 {
            at -= 7;
        }
        return Some(at * 86400 + secs);
    }
    let n: i64 = d.trim_start_matches('J').parse().ok()?;
    Some((Date { year, month: 1, day: 1 }.days() + n - d.starts_with('J') as i64) * 86400 + secs)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
impl Date {
    /// Days since 1970-01-01.
    pub fn days(&self) -> i64 {
        let y = self.year - (self.month <= 2) as i64;
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * ((self.month as i64 + 9) % 12) + 2) / 5 + self.day as i64 - 1;
        era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
    }

    pub fn from_days(z: i64) -> Date {
        let z = z + 719468;
        let era = z.div_euclid(146097);
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date { year: yoe + era * 400 + (month <= 2) as i64, month, day: (doy - (153 * mp + 2) / 5 + 1) as u32 }
    }

    pub fn weekday(&self) -> &'static str {
        DAYS[(self.days() + 4).rem_euclid(7) as usize]
    }
}

/// A moment on a clock somewhere.
#[derive(Clone, Debug)]
pub struct Local {
    pub date: Date,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub offset: i32,
    pub zone: String,
}

impl Local {
    pub fn at(z: &Zone, t: i64) -> Local {
        let (offset, zone) = z.at(t);
        let l = t + offset as i64;
        let s = l.rem_euclid(86400) as u32;
        Local { date: Date::from_days(l.div_euclid(86400)), hour: s / 3600, minute: s / 60 % 60, second: s % 60, offset, zone }
    }

    pub fn now() -> Local {
        Local::at(&Zone::local(), now() as i64)
    }

    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", self.date.year, self.date.month, self.date.day, self.hour, self.minute, self.second)
    }

    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    pub fn long(&self) -> String {
        format!("{}, {} {} {}", self.date.weekday(), self.date.day, MONTHS[self.date.month as usize - 1], self.date.year)
    }
}

/// Seconds since 1970 of "2026-01-31T12:30:05.123Z"; nought if it is not one.
pub fn stamp(t: &str) -> u64 {
    let n = |r: std::ops::Range<usize>| t.get(r).and_then(|x| x.parse::<i64>().ok());
    let read = || {
        let d = Date { year: n(0..4)?, month: n(5..7)? as u32, day: n(8..10)? as u32 };
        Some(d.days() * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19).unwrap_or(0))
    };
    read().map_or(0, |s: i64| s.max(0) as u64)
}

/// "3 minutes ago", "yesterday", "12 May".
pub fn ago(then: u64, zone: &Zone) -> String {
    let n = now();
    let s = n.saturating_sub(then);
    let some = |v: u64, u: &str| format!("{v} {u}{} ago", if v == 1 { "" } else { "s" });
    let (a, b) = (Local::at(zone, then as i64), Local::at(zone, n as i64));
    match (b.date.days() - a.date.days(), s) {
        (_, 0..60) => "just now".into(),
        (_, 60..3600) => some(s / 60, "minute"),
        (0, _) => some(s / 3600, "hour"),
        (1, _) => format!("yesterday, {}", a.clock()),
        (2..7, _) => format!("{}, {}", a.date.weekday(), a.clock()),
        _ if a.date.year == b.date.year => format!("{} {}", a.date.day, MONTHS[a.date.month as usize - 1]),
        _ => format!("{} {} {}", a.date.day, &MONTHS[a.date.month as usize - 1][..3], a.date.year),
    }
}

/// Places people ask about that no zone is named after. Countries are here only
/// when the first of their zones is not the one most people live in.
const CITIES: &[(&str, &str)] = &[
    ("Beijing", "Asia/Shanghai"), ("Mumbai", "Asia/Kolkata"), ("Delhi", "Asia/Kolkata"), ("New Delhi", "Asia/Kolkata"), ("Bangalore", "Asia/Kolkata"),
    ("San Francisco", "America/Los_Angeles"), ("Seattle", "America/Los_Angeles"), ("San Diego", "America/Los_Angeles"), ("Las Vegas", "America/Los_Angeles"),
    ("California", "America/Los_Angeles"), ("Boston", "America/New_York"), ("Washington", "America/New_York"), ("Miami", "America/New_York"),
    ("Atlanta", "America/New_York"), ("Philadelphia", "America/New_York"), ("Dallas", "America/Chicago"), ("Houston", "America/Chicago"),
    ("Austin", "America/Chicago"), ("Texas", "America/Chicago"), ("Montreal", "America/Toronto"), ("Ottawa", "America/Toronto"),
    ("Munich", "Europe/Berlin"), ("Hamburg", "Europe/Berlin"), ("Frankfurt", "Europe/Berlin"), ("Cologne", "Europe/Berlin"),
    ("Barcelona", "Europe/Madrid"), ("Milan", "Europe/Rome"), ("Geneva", "Europe/Zurich"),
    ("England", "Europe/London"), ("UK", "Europe/London"),
    ("Edinburgh", "Europe/London"), ("Manchester", "Europe/London"), ("Rio de Janeiro", "America/Sao_Paulo"), ("Brasilia", "America/Sao_Paulo"),
    ("Abu Dhabi", "Asia/Dubai"), ("UAE", "Asia/Dubai"), ("Isfahan", "Asia/Tehran"), ("Shiraz", "Asia/Tehran"), ("Mashhad", "Asia/Tehran"),
    ("Ankara", "Europe/Istanbul"), ("Osaka", "Asia/Tokyo"), ("Kyoto", "Asia/Tokyo"),
    ("Korea", "Asia/Seoul"), ("Shenzhen", "Asia/Shanghai"), ("Hanoi", "Asia/Ho_Chi_Minh"), ("Saint Petersburg", "Europe/Moscow"),
    ("Canberra", "Australia/Sydney"), ("Wellington", "Pacific/Auckland"), ("Cape Town", "Africa/Johannesburg"),
    ("Hawaii", "Pacific/Honolulu"), ("UTC", "Etc/UTC"), ("GMT", "Etc/GMT"), ("EST", "America/New_York"), ("PST", "America/Los_Angeles"),
    ("CST", "America/Chicago"), ("CET", "Europe/Berlin"), ("IST", "Asia/Kolkata"), ("JST", "Asia/Tokyo"), ("BST", "Europe/London"),
    ("Brazil", "America/Sao_Paulo"), ("Russia", "Europe/Moscow"), ("Australia", "Australia/Sydney"), ("Canada", "America/Toronto"),
    ("Ukraine", "Europe/Kyiv"), ("USA", "America/New_York"),
    ("EDT", "America/New_York"), ("PDT", "America/Los_Angeles"), ("CEST", "Europe/Berlin"), ("AEST", "Australia/Sydney"), ("South Korea", "Asia/Seoul"),
    ("KST", "Asia/Seoul"), ("PT", "America/Los_Angeles"), ("ET", "America/New_York"), ("CT", "America/Chicago"),
];

/// The country a zone is in, as two letters.
pub fn country(zone: &str) -> String {
    zones::zones().iter().find(|z| z.1 == zone).map(|z| z.0.clone()).unwrap_or_default()
}

/// "japan", or only its beginning when `part` will do.
fn zone_of_country(q: &str, part: bool) -> Option<(String, String)> {
    let fits = |name: String| if part { name.starts_with(q) } else { name == q };
    let (code, name) = zones::countries().iter().find(|c| fits(c.1.to_lowercase()))?;
    let zone = zones::zones().iter().find(|z| z.0 == *code)?;
    Some((name.clone(), zone.1.clone()))
}

/// The place someone named, and its zone.
pub fn place(name: &str) -> Option<(String, String)> {
    let q = name.trim().to_lowercase();
    if q.len() < 2 {
        return None;
    }
    if let Some(c) = CITIES.iter().find(|c| c.0.to_lowercase() == q) {
        return Some((c.0.into(), c.1.into()));
    }
    let mut near = None;
    for (_, z) in zones::zones() {
        let city = z.rsplit('/').next()?.replace('_', " ");
        let low = city.to_lowercase();
        if low == q {
            return Some((city, z.clone()));
        }
        if q.len() > 3 && low.starts_with(&q) && near.is_none() {
            near = Some((city, z.clone()));
        }
    }
    let begins = || CITIES.iter().find(|c| c.0.to_lowercase().starts_with(&q)).map(|c| (c.0.into(), c.1.into()));
    let long = q.len() > 3;
    zone_of_country(&q, false).or(near).or_else(|| long.then(begins).flatten()).or_else(|| long.then(|| zone_of_country(&q, true)).flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        for d in [0, 1, 59, 60, 11016, 20000, -1, -800000] {
            assert_eq!(Date::from_days(d).days(), d);
        }
        assert_eq!(Date { year: 2026, month: 12, day: 23 }.weekday(), "Wednesday");
    }

    #[test]
    fn zones() {
        let b = Zone::named("Europe/Berlin").unwrap();
        // 2050 is past every table, so this uses the rule.
        let t = |m| Date { year: 2050, month: m, day: 1 }.days() * 86400;
        assert_eq!(b.at(t(7)).0, 7200);
        assert_eq!(b.at(t(1)).0, 3600);
        let s = Zone::named("Australia/Sydney").unwrap();
        assert_eq!((s.at(t(1)).0, s.at(t(7)).0), (39600, 36000));
        assert_eq!(place("tokyo").unwrap().1, "Asia/Tokyo");
        assert_eq!(place("new york").unwrap().1, "America/New_York");
        assert_eq!(place("Germany").unwrap(), ("Germany".into(), "Europe/Berlin".into()));
        assert_eq!(place("switz").unwrap().1, "Europe/Zurich");
        assert_eq!(place("brazil").unwrap().1, "America/Sao_Paulo");
    }
}
