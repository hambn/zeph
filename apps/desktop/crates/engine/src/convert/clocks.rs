//! One moment in two places.

use super::say;
use crate::maths::Answer;
use crate::time::{self, Local, Zone};

/// One moment in two places.
#[derive(Clone, Debug, PartialEq)]
pub struct Clocks {
    /// Seconds since 1970.
    pub at: i64,
    /// The moment is now, and moves on.
    pub now: bool,
    pub from: Spot,
    pub to: Spot,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    pub zone: Zone,
    /// Two letters, or none for UTC and the like.
    pub country: String,
}

impl Spot {
    fn find(p: &str) -> Option<Spot> {
        let p = p.trim().trim_start_matches("in ").trim_start_matches("the ").trim_end_matches(" time").trim();
        if matches!(p, "here" | "local" | "my time" | "home") {
            return Some(Spot::here());
        }
        let (name, z) = time::place(p)?;
        Some(Spot { zone: Zone::named(&z)?, country: time::country(&z), name })
    }

    pub fn here() -> Spot {
        let z = time::here();
        let name = z.rsplit('/').next().unwrap_or("").replace('_', " ");
        Spot { zone: Zone::local(), country: time::country(&z), name: if name.is_empty() { "Here".into() } else { name } }
    }

    /// The same moment somewhere people often ask about.
    pub fn others(except: &[&Spot]) -> Vec<Spot> {
        ["Los Angeles", "New York", "London", "Berlin", "Tehran", "Dubai", "Delhi", "Singapore", "Tokyo", "Sydney", "UTC"].iter().filter(|n| except.iter().all(|e| e.name != **n)).filter_map(|n| Spot::find(n)).collect()
    }
}

impl Clocks {
    pub fn read(text: &str) -> Option<Clocks> {
        let t = text.trim().trim_end_matches('?').to_lowercase();
        let mut t = t.as_str();
        for w in ["what's the ", "whats the ", "what ", "is the ", "is ", "the ", "current ", "local "] {
            t = t.strip_prefix(w).unwrap_or(t);
        }
        let now = time::now() as i64;
        let two = |p: &str| [" and ", " vs ", " to ", " in "].iter().find_map(|w| p.split_once(w)).and_then(|(a, b)| Some((Spot::find(a)?, Spot::find(b)?)));
        let word = ["time now in ", "time is it in ", "time in ", "time at ", "time difference between ", "time difference ", "time zone ", "timezone ", "time ", "now in ", "clock "].iter().find_map(|w| t.strip_prefix(w));
        if let Some(p) = word.or_else(|| [" time now", " time difference", " time zone", " time", " now"].iter().find_map(|w| t.strip_suffix(w))).filter(|p| p.len() > 1) {
            if p.starts_with(|c: char| c.is_ascii_digit()) {
                return Clocks::read(p);
            }
            let (from, to) = match two(p) {
                Some(p) => p,
                None => (Spot::here(), Spot::find(p)?),
            };
            return Some(Clocks { at: now, now: true, from, to });
        }
        if let Some((from, to)) = t.split_once(" vs ").and_then(|_| two(t)) {
            return Some(Clocks { at: now, now: true, from, to });
        }
        // "3pm london in tokyo", "9:30 in new york to berlin", "15:00 tokyo"
        let end = t.find(' ').map(|i| if t[i + 1..].starts_with("am") || t[i + 1..].starts_with("pm") { i + 3 } else { i }).filter(|i| t.is_char_boundary(*i))?;
        let m = hour(&t[..end])?;
        let rest = t[end..].trim();
        let bare = rest.strip_prefix("in ").or_else(|| rest.strip_prefix("at ")).unwrap_or(rest);
        let (from, to) = match two(bare) {
            Some(p) => p,
            // "3pm in tokyo" asks what that is there; "3pm tokyo", what it is here.
            None if rest.starts_with("in ") || rest.starts_with("to ") => (Spot::here(), Spot::find(bare.trim_start_matches("to "))?),
            None => (Spot::find(bare)?, Spot::here()),
        };
        let d = Local::at(&from.zone, now);
        Some(Clocks { at: (d.date.days() * 1440 + m) * 60 - d.offset as i64, now: false, from, to })
    }

    /// The moment `shift` minutes later, as one line: "9:30 tomorrow".
    pub fn result(&self, shift: i64) -> String {
        let at = self.at + shift * 60;
        let (a, b) = (Local::at(&self.from.zone, at), Local::at(&self.to.zone, at));
        let day = match b.date.days() - a.date.days() {
            0 => "",
            1 => ", the next day",
            _ => ", the day before",
        };
        format!("{}{day}", b.clock())
    }

    /// "Wed 14:00 in London, 09:00 in New York".
    pub fn both(&self, shift: i64) -> String {
        let at = self.at + shift * 60;
        let say = |s: &Spot| {
            let l = Local::at(&s.zone, at);
            format!("{} {} in {}", &l.date.weekday()[..3], l.clock(), s.name)
        };
        format!("{} = {}", say(&self.from), say(&self.to))
    }

    pub fn answer(&self, shift: i64) -> Answer {
        let at = self.at + shift * 60;
        let (l, r) = (Local::at(&self.from.zone, at), Local::at(&self.to.zone, at));
        let asked = if self.now && shift == 0 { format!("Time in {}", self.to.name) } else { format!("{} in {} is, in {}", l.clock(), self.from.name, self.to.name) };
        let mut a = say(asked, self.result(shift), r.clock(), "World clock");
        a.forms = vec![("Date".into(), r.long()), ("Difference".into(), apart(r.offset - l.offset, &self.from.name)), ("Zone".into(), if r.zone.starts_with(['+', '-']) { format!("UTC{}:{}", &r.zone[..3], r.zone.get(3..5).unwrap_or("00")) } else { r.zone.clone() })];
        a
    }
}

/// "15:30", "3pm", "3:30 pm".
fn hour(s: &str) -> Option<i64> {
    let t = s.trim().to_lowercase().replace(' ', "");
    let (t, add) = if let Some(t) = t.strip_suffix("pm") { (t.to_string(), Some(12)) } else if let Some(t) = t.strip_suffix("am") { (t.to_string(), Some(0)) } else { (t, None) };
    if t == "noon" {
        return Some(720);
    }
    let (h, m) = t.split_once(':').map_or_else(|| add.map(|_| (t.as_str(), "0")), Some)?;
    let (mut h, m): (i64, i64) = (h.parse().ok()?, m.parse().ok()?);
    if let Some(a) = add {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + a;
    }
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

pub fn apart(s: i32, from: &str) -> String {
    let m = s.abs() / 60;
    if m == 0 {
        return format!("The same time as {from}");
    }
    let t = if m % 60 == 0 { format!("{} hour{}", m / 60, if m == 60 { "" } else { "s" }) } else { format!("{} h {} min", m / 60, m % 60) };
    format!("{t} {} {from}", if s > 0 { "ahead of" } else { "behind" })
}

pub fn clocks(text: &str) -> Option<Answer> {
    Clocks::read(text).map(|c| c.answer(0))
}
