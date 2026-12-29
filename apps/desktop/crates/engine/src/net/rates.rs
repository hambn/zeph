//! Exchange rates.

use super::fetch;
use crate::{dirs, time};

/// How much of each currency one euro buys.
#[derive(Clone, Debug, Default)]
pub struct Rates {
    pub day: String,
    /// When they were fetched.
    pub at: u64,
    pub list: Vec<(String, f64)>,
}

impl Rates {
    pub fn read(xml: &str, at: u64) -> Option<Rates> {
        let mut r = Rates { at, list: vec![("EUR".into(), 1.0)], ..Rates::default() };
        let attr = |t: &str, k: &str| t.split_once(&format!("{k}=")).and_then(|x| x.1.get(1..)?.split(['\'', '"']).next().map(str::to_string));
        for t in xml.split('<').filter(|t| t.starts_with("Cube")) {
            if let Some(d) = attr(t, "time") {
                r.day = d;
            }
            if let (Some(c), Some(v)) = (attr(t, "currency"), attr(t, "rate").and_then(|v| v.parse().ok())) {
                r.list.push((c, v));
            }
        }
        (r.list.len() > 5).then_some(r)
    }

    /// The rates fetched last, if there are any.
    pub fn load() -> Option<Rates> {
        let p = dirs::cache().join("rates.xml");
        let at = p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Rates::read(&std::fs::read_to_string(p).ok()?, at)
    }

    pub fn fetch() -> Result<Rates, String> {
        let body = fetch("https://www.ecb.europa.eu/stats/eurofxref/eurofxref-daily.xml")?;
        let r = Rates::read(&body, time::now()).ok_or("The rates could not be read")?;
        let _ = std::fs::create_dir_all(dirs::cache());
        let _ = dirs::write(&dirs::cache().join("rates.xml"), body.as_bytes());
        Ok(r)
    }

    pub fn get(&self, code: &str) -> Option<f64> {
        self.list.iter().find(|r| r.0 == code).map(|r| r.1)
    }

    pub fn old(&self) -> bool {
        time::now().saturating_sub(self.at) > 86400
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_rates() {
        let r = Rates::read("<Cube time='2026-12-22'><Cube currency='USD' rate='1.25'/><Cube currency='JPY' rate='180'/><Cube currency='A' rate='1'/><Cube currency='B' rate='1'/><Cube currency='C' rate='1'/></Cube>", 0).unwrap();
        assert_eq!((r.day.as_str(), r.get("USD")), ("2026-12-22", Some(1.25)));
    }
}
