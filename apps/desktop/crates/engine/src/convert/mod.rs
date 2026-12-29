//! Units, money, clocks and dates.

mod clocks;
mod dates;
mod money;
mod units;
pub use clocks::{Clocks, Spot, apart, clocks};
pub use dates::dates;
pub use money::currency;
pub use units::units;

use crate::maths::Answer;

fn say(asked: String, result: String, copy: String, kind: &'static str) -> Answer {
    Answer { asked, result, copy, kind, forms: Vec::new() }
}

/// The two sides of "… to …".
fn split(s: &str) -> Vec<(&str, &str)> {
    let mut v = Vec::new();
    for w in [" to ", " into ", " as ", " = ", " -> ", " → ", " in "] {
        if let Some((a, b)) = s.rsplit_once(w) {
            v.push((a.trim(), b.trim().trim_end_matches('?').trim()));
        }
    }
    v
}

/// Anything here but money, which may need rates first.
pub fn answer(text: &str) -> Option<Answer> {
    if text.len() > 200 {
        return None;
    }
    units(text).or_else(|| dates(text)).or_else(|| clocks(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Rates;
    #[test]
    fn measures() {
        for (q, want) in [
            ("5 ft 10 in to cm", "177.8 cm"), ("5'10\" to cm", "177.8 cm"), ("100 km/h to mph", "62.13712 mph"), ("12 kg", "26.45547 lb"), ("72 f in c", "22.22 °C"), ("72°F to °C", "22.22 °C"), ("1/2 cup to ml", "118.2941 mL"),
            ("8 GB to MiB", "7629.395 MiB"), ("100 Mb to MB", "12.5 MB"), ("30 mpg to l/100km", "7.840486 L/100km"), ("2 weeks in days", "14 days"), ("10 m2 to sq ft", "107.6391 ft²"), ("feet in a mile", "5280 ft"), ("3 in to cm", "7.62 cm"), ("90 deg to rad", "1.570796 rad"), ("0 c to f", "32 °F"), ("-40 c to f", "−40 °F"),
        ] {
            let a = units(q).unwrap_or_else(|| panic!("nothing for {q}"));
            assert_eq!(a.result, want, "{q}");
        }
        for q in ["firefox", "7zip", "note 3", "2+2", "5 apples"] {
            assert!(answer(q).is_none(), "{q}: {:?}", answer(q));
        }
        assert_eq!(units("70 in to ft").unwrap().forms[0].1, "5 ft 10 in");
    }

    #[test]
    fn cash_and_days() {
        let r = Rates { day: "2026-12-22".into(), at: 0, list: vec![("EUR".into(), 1.0), ("USD".into(), 1.25), ("GBP".into(), 0.8), ("KES".into(), 150.0)] };
        let q = |s: &str| currency(s, Some(&r), "EUR").flatten().unwrap_or_else(|| panic!("{s}")).result;
        assert_eq!((q("$20 to eur").as_str(), q("20 gbp in usd").as_str(), q("1.5k usd").as_str(), q("usd to eur").as_str()), ("€16", "$31.25", "€1200", "€0.80"));
        assert_eq!(q("300 kes"), "€2", "money that only the rates know");
        assert!(currency("$20 to eur", None, "EUR") == Some(None) && currency("20 kg", None, "EUR").is_none());
        assert_eq!(dates("days between 1 jan 2026 and 2026-03-01").unwrap().result, "59 days");
        assert_eq!(dates("1 month after 31 january 2027").unwrap().result, "Sunday, 28 February 2027");
        assert!(dates("days until christmas").is_some() && dates("today + 45 days").is_some() && dates("firefox - 3").is_none());
        assert_eq!(clocks("15:00 tokyo in utc").unwrap().result, "06:00");
        assert_eq!(clocks("9pm utc to jst").unwrap().result, "06:00, the next day");
        let c = Clocks::read("tokyo vs new york").unwrap();
        assert_eq!((c.from.country.as_str(), c.to.country.as_str(), c.now), ("JP", "US", true));
        for t in ["tokyo time", "time tokyo", "time difference tokyo", "3pm est", "what time is it in brazil?", "9am est to jst", "time in london and paris"] {
            assert!(Clocks::read(t).is_some(), "{t}");
        }
        for t in ["time", "time machine", "3 apples", "3 london", "now playing", "vlc vs mpv", "12:30"] {
            assert!(Clocks::read(t).is_none(), "{t}");
        }
        assert!(clocks("time in tokyo").is_some() && clocks("3pm london in new york").is_some() && clocks("half time").is_none());
    }
}
