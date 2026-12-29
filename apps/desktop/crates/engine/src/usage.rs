//! What gets used, and when, so the right things are on top.

use crate::dirs;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Use {
    /// Uses, fading by a little each day.
    pub count: f32,
    /// The same for each quarter of the day.
    pub part: [f32; 4],
    /// Seconds since 1970.
    pub last: u64,
}

#[derive(Default)]
pub struct Usage {
    map: HashMap<String, Use>,
}

const FADE: f32 = 0.96;

impl Use {
    fn faded(&self, now: u64) -> f32 {
        FADE.powf(now.saturating_sub(self.last) as f32 / 86400.0)
    }
}

impl Usage {
    pub fn load() -> Usage {
        let mut map = HashMap::new();
        for l in std::fs::read_to_string(dirs::state().join("usage")).unwrap_or_default().lines() {
            let f: Vec<&str> = l.splitn(7, '\t').collect();
            if let [key, last, n, a, b, c, d] = f[..] {
                let p = |s: &str| s.parse().unwrap_or(0.0);
                map.insert(key.to_string(), Use { count: p(n), part: [p(a), p(b), p(c), p(d)], last: last.parse().unwrap_or(0) });
            }
        }
        Usage { map }
    }

    pub fn save(&self) {
        let mut out = String::new();
        for (k, u) in &self.map {
            out += &format!("{k}\t{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\n", u.last, u.count, u.part[0], u.part[1], u.part[2], u.part[3]);
        }
        let _ = dirs::write(&dirs::state().join("usage"), out.as_bytes());
    }

    /// `hour` is the local hour of the day.
    pub fn add(&mut self, key: &str, now: u64, hour: u32) {
        if key.contains(['\t', '\n']) {
            return;
        }
        let u = self.map.entry(key.to_string()).or_default();
        let k = u.faded(now);
        u.count = u.count * k + 1.0;
        u.part.iter_mut().for_each(|p| *p *= k);
        u.part[(hour / 6) as usize % 4] += 1.0;
        u.last = now;
        if self.map.len() > 4000 {
            self.map.retain(|_, u| u.count * u.faded(now) > 0.2);
        }
    }

    /// How likely this is wanted now.
    pub fn weight(&self, key: &str, now: u64, hour: u32) -> f32 {
        self.map.get(key).map_or(0.0, |u| {
            let k = u.faded(now);
            // Something opened minutes ago is often wanted again.
            let fresh = 1.0 + 0.6 * (-(now.saturating_sub(u.last) as f32) / 7200.0).exp();
            (u.count + 1.5 * u.part[(hour / 6) as usize % 4]) * k * fresh
        })
    }

    /// What use adds to a match, from 0 to 0.7.
    pub fn boost(&self, key: &str, now: u64) -> f32 {
        self.map.get(key).map_or(0.0, |u| (u.count * u.faded(now) / 6.0).min(0.7))
    }

    /// How often it was used, the latest counting more.
    pub fn count(&self, key: &str, now: u64) -> f32 {
        self.map.get(key).map_or(0.0, |u| u.count * u.faded(now))
    }

    pub fn last(&self, key: &str) -> u64 {
        self.map.get(key).map_or(0, |u| u.last)
    }

    pub fn forget(&mut self, key: &str) {
        self.map.remove(key);
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.save();
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn keys<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a str> {
        self.map.keys().filter_map(move |k| k.strip_prefix(prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefers_the_time_of_day() {
        let mut u = Usage::default();
        let day = 86400;
        for d in 0..5 {
            u.add("mail", d * day + 9 * 3600, 9);
            u.add("game", d * day + 21 * 3600, 21);
        }
        let now = 5 * day;
        assert!(u.weight("mail", now + 8 * 3600, 8) > u.weight("game", now + 8 * 3600, 8));
        assert!(u.weight("game", now + 20 * 3600, 20) > u.weight("mail", now + 20 * 3600, 20));
        assert!(u.boost("mail", now) <= 0.7);
    }
}
