//! Units of measure.

use super::{say, split};
use crate::maths::Answer;
use crate::maths::expr::{number, plain, read};

pub(super) struct Unit {
    kind: &'static str,
    /// What it is written as after a number.
    sign: &'static str,
    name: &'static str,
    /// How many of the kind's own unit it holds.
    size: f64,
    words: &'static [&'static str],
}

macro_rules! units { ($($kind:literal: $($sign:literal $name:literal $size:literal [$($w:literal)*],)*;)*) => { &[$($(Unit { kind: $kind, sign: $sign, name: $name, size: $size, words: &[$($w),*] },)*)*] } }

#[rustfmt::skip]
const UNITS: &[Unit] = units! {
    "Length": "m" "metres" 1.0 ["metre" "meter" "meters"], "km" "kilometres" 1000.0 ["kilometre" "kilometer" "kilometers" "kms"], "cm" "centimetres" 0.01 ["centimetre" "centimeter" "centimeters"], "mm" "millimetres" 0.001 ["millimetre" "millimeter" "millimeters"],
        "ft" "feet" 0.3048 ["foot" "'"], "in" "inches" 0.0254 ["inch" "\""], "yd" "yards" 0.9144 ["yard"], "mi" "miles" 1609.344 ["mile"], "µm" "micrometres" 1e-6 ["um" "micron" "microns" "micrometer" "micrometers"], "nm" "nanometres" 1e-9 ["nanometer" "nanometers"],
        "nmi" "nautical miles" 1852.0 ["nautical mile"], "ly" "light years" 9.4607304725808e15 ["light year" "lightyear" "lightyears"], "au" "astronomical units" 149597870700.0 ["astronomical unit"],;
    "Weight": "kg" "kilograms" 1.0 ["kilogram" "kilo" "kilos" "kgs"], "g" "grams" 0.001 ["gram" "gramme" "grammes"], "lb" "pounds" 0.45359237 ["pound" "lbs"], "oz" "ounces" 0.028349523125 ["ounce"], "mg" "milligrams" 1e-6 ["milligram"], "st" "stone" 6.35029318 ["stones"],
        "t" "tonnes" 1000.0 ["tonne" "ton" "tons"], "µg" "micrograms" 1e-9 ["ug" "mcg" "microgram"], "ct" "carats" 0.0002 ["carat"], "short tons" "short tons" 907.18474 ["short ton" "us ton" "us tons"],;
    "Temperature": "°C" "Celsius" 1.0 ["c" "degrees c" "degrees celsius" "centigrade"], "°F" "Fahrenheit" 1.0 ["f" "degrees f" "degrees fahrenheit"], "K" "kelvin" 1.0 ["kelvins"],;
    "Volume": "L" "litres" 1.0 ["litre" "liter" "liters"], "mL" "millilitres" 0.001 ["millilitre" "milliliter" "milliliters"], "gal" "US gallons" 3.785411784 ["gallon" "gallons" "us gal"], "cups" "US cups" 0.2365882365 ["cup"], "fl oz" "US fluid ounces" 0.0295735295625 ["floz" "fluid ounce" "fluid ounces"],
        "pt" "US pints" 0.473176473 ["pint" "pints"], "qt" "US quarts" 0.946352946 ["quart" "quarts"], "tbsp" "tablespoons" 0.01478676478125 ["tablespoon"], "tsp" "teaspoons" 0.00492892159375 ["teaspoon"], "m³" "cubic metres" 1000.0 ["m3" "cubic metre" "cubic meter" "cubic meters"], "cm³" "cubic centimetres" 0.001 ["cm3" "cc"], "ft³" "cubic feet" 28.316846592 ["ft3" "cubic foot"], "UK gal" "UK gallons" 4.54609 ["uk gallon" "imperial gallon" "imperial gallons"], "UK pt" "UK pints" 0.56826125 ["uk pint" "imperial pint" "imperial pints"],;
    "Area": "m²" "square metres" 1.0 ["m2" "sqm" "square metre" "square meter" "square meters"], "ft²" "square feet" 0.09290304 ["ft2" "sqft" "sq ft" "square foot"], "ha" "hectares" 10000.0 ["hectare"], "acres" "acres" 4046.8564224 ["acre" "ac"], "km²" "square kilometres" 1e6 ["km2" "square kilometer" "square kilometers"], "mi²" "square miles" 2589988.110336 ["mi2" "sq mi" "square mile"], "cm²" "square centimetres" 1e-4 ["cm2" "square centimeters"], "in²" "square inches" 0.00064516 ["in2" "sq in"], "yd²" "square yards" 0.83612736 ["yd2" "square yard"],;
    "Speed": "km/h" "kilometres an hour" 1.0 ["kmh" "kph" "kmph"], "mph" "miles an hour" 1.609344 ["mi/h"], "m/s" "metres a second" 3.6 ["mps"], "kn" "knots" 1.852 ["knot" "kt" "kts"], "ft/s" "feet a second" 1.09728 ["fps"], "Mach" "Mach" 1225.044 [],;
    "Time": "s" "seconds" 1.0 ["second" "sec" "secs"], "min" "minutes" 60.0 ["minute" "mins"], "h" "hours" 3600.0 ["hour" "hr" "hrs"], "days" "days" 86400.0 ["day" "d"], "weeks" "weeks" 604800.0 ["week" "wk" "wks"], "months" "months" 2629746.0 ["month"], "years" "years" 31556952.0 ["year" "yr" "yrs"], "ms" "milliseconds" 0.001 ["millisecond"], "µs" "microseconds" 1e-6 ["us" "microsecond"], "ns" "nanoseconds" 1e-9 ["nanosecond"],;
    "Data": "MB" "megabytes" 1e6 ["megabyte"], "GB" "gigabytes" 1e9 ["gigabyte" "gigs"], "TB" "terabytes" 1e12 ["terabyte"], "kB" "kilobytes" 1000.0 ["kilobyte"], "bytes" "bytes" 1.0 ["byte"], "bits" "bits" 0.125 ["bit"], "PB" "petabytes" 1e15 ["petabyte"], "KiB" "kibibytes" 1024.0 ["kibibyte"], "MiB" "mebibytes" 1048576.0 ["mebibyte"], "GiB" "gibibytes" 1073741824.0 ["gibibyte"], "TiB" "tebibytes" 1099511627776.0 ["tebibyte"], "Mbit" "megabits" 125000.0 ["megabit" "Mb"], "Gbit" "gigabits" 1.25e8 ["gigabit" "Gb"], "kbit" "kilobits" 125.0 ["kilobit" "kb"],;
    "Data rate": "Mbps" "megabits a second" 1.0 ["mbit/s"], "MB/s" "megabytes a second" 8.0 [], "Gbps" "gigabits a second" 1000.0 ["gbit/s"], "kbps" "kilobits a second" 0.001 ["kbit/s"], "GB/s" "gigabytes a second" 8000.0 [], "kB/s" "kilobytes a second" 0.008 [], "MiB/s" "mebibytes a second" 8.388608 [],;
    "Energy": "J" "joules" 1.0 ["joule"], "kJ" "kilojoules" 1000.0 ["kilojoule"], "kcal" "kilocalories" 4184.0 ["kilocalorie" "calories" "calorie" "cal"], "kWh" "kilowatt hours" 3.6e6 ["kilowatt hour"], "Wh" "watt hours" 3600.0 ["watt hour"], "BTU" "British thermal units" 1055.05585262 ["btus"], "eV" "electronvolts" 1.602176634e-19 ["electronvolt"],;
    "Power": "W" "watts" 1.0 ["watt"], "kW" "kilowatts" 1000.0 ["kilowatt"], "hp" "horsepower" 745.6998715822702 [], "PS" "metric horsepower" 735.49875 [], "MW" "megawatts" 1e6 ["megawatt"],;
    "Pressure": "bar" "bars" 1.0 [], "psi" "pounds per square inch" 0.06894757293168 [], "kPa" "kilopascals" 0.01 ["kilopascal"], "atm" "atmospheres" 1.01325 ["atmosphere"], "Pa" "pascals" 1e-5 ["pascal"], "hPa" "hectopascals" 0.001 ["mbar" "millibar"], "mmHg" "millimetres of mercury" 0.00133322387415 ["torr"],;
    "Angle": "°" "degrees" 1.0 ["deg" "degree"], "rad" "radians" 57.29577951308232 ["radian"], "turns" "turns" 360.0 ["turn"], "grad" "gradians" 0.9 ["gradian"], "arcmin" "arc minutes" 0.016666666666666666 [],;
    "Fuel use": "L/100km" "litres per 100 km" 1.0 ["l/100"], "mpg" "miles per US gallon" 1.0 ["miles per gallon"], "UK mpg" "miles per UK gallon" 1.0 ["mpg uk"], "km/L" "kilometres per litre" 1.0 ["kmpl"],;
    "Force": "N" "newtons" 1.0 ["newton"], "kN" "kilonewtons" 1000.0 ["kilonewton"], "lbf" "pounds of force" 4.4482216152605 [], "kgf" "kilograms of force" 9.80665 [],;
    "Frequency": "Hz" "hertz" 1.0 [], "kHz" "kilohertz" 1000.0 [], "MHz" "megahertz" 1e6 [], "GHz" "gigahertz" 1e9 [], "rpm" "turns a minute" 0.016666666666666666 [],;
};
impl Unit {
    fn base(&self, v: f64) -> f64 {
        match self.sign {
            "°F" => (v - 32.0) / 1.8,
            "K" => v - 273.15,
            "mpg" => 235.214583 / v,
            "UK mpg" => 282.480936 / v,
            "km/L" => 100.0 / v,
            _ => v * self.size,
        }
    }

    fn back(&self, v: f64) -> f64 {
        match self.sign {
            "°F" => v * 1.8 + 32.0,
            "K" => v + 273.15,
            "mpg" | "UK mpg" | "km/L" => self.base(v),
            _ => v / self.size,
        }
    }

    fn write(&self, v: f64) -> String {
        // Nobody reads a thermometer to a millionth.
        let v = if self.kind == "Temperature" { (v * 100.0).round() / 100.0 } else { v };
        let gap = if self.sign == "°" { "" } else { " " };
        format!("{}{gap}{}", number(neat(v)), self.sign)
    }
}

/// Seven figures are enough for measures.
pub(super) fn neat(v: f64) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let d = 10f64.powf(6.0 - v.abs().log10().floor());
    if v.abs() >= 1e7 || !d.is_finite() { (v * 100.0).round() / 100.0 } else { (v * d).round() / d }
}

fn unit(w: &str) -> Option<&'static Unit> {
    let w = w.trim().trim_end_matches('.');
    // Letters matter in "MB" and "Mb", but nobody types "KG" to mean something else.
    UNITS.iter().find(|u| u.sign == w || u.words.contains(&w)).or_else(|| {
        let l = w.to_lowercase();
        UNITS.iter().find(|u| u.sign.to_lowercase() == l || u.name.to_lowercase() == l || u.words.contains(&l.as_str()))
    })
}

/// "5 ft 10 in" and the like: a value in the kind's own unit, and the last unit named.
fn amount(s: &str) -> Option<(f64, Vec<(f64, &'static Unit)>)> {
    let mut parts: Vec<(f64, &'static Unit)> = Vec::new();
    let mut rest = s.trim();
    while !rest.is_empty() {
        // The sum runs up to the first letter that begins a unit.
        let cut = rest.char_indices().map(|c| c.0).filter(|i| *i > 0).find(|i| {
            let r = rest[*i..].trim_start();
            r.starts_with(|c: char| c.is_alphabetic() || "'\"°µ".contains(c)) && read(&rest[..*i]).is_some_and(|x| x.vars().is_empty())
        })?;
        let v = read(&rest[..cut])?.eval(&[]);
        let tail = rest[cut..].trim_start();
        // The longest run of words that is a unit, up to the next number.
        let end = tail.char_indices().skip(1).find(|(i, c)| c.is_ascii_digit() && tail[..*i].ends_with([' ', '\'', '"']) || c.is_ascii_digit() && unit(&tail[..*i]).is_some() && unit(&tail[..*i + 1]).is_none()).map_or(tail.len(), |c| c.0);
        let u = unit(tail[..end].trim().trim_end_matches(" and").trim_end_matches(','))?;
        if !v.is_finite() || parts.first().is_some_and(|p| p.1.kind != u.kind) {
            return None;
        }
        parts.push((v, u));
        rest = tail[end..].trim_start();
    }
    let total = parts.iter().map(|(v, u)| u.base(*v)).sum();
    (!parts.is_empty()).then_some((total, parts))
}

pub fn units(text: &str) -> Option<Answer> {
    let t = text.trim().trim_start_matches("convert ").trim_start_matches("how much is ").trim_start_matches("what is ");
    if !t.contains(|c: char| c.is_ascii_digit()) {
        // "cups in a gallon", "how many feet in a mile"
        let t = t.trim_start_matches("how many ");
        let (a, b) = t.split_once(" in a ").or_else(|| t.split_once(" in an "))?;
        let (to, from) = (unit(a)?, unit(b)?);
        return (to.kind == from.kind).then(|| turned(1.0, from.base(1.0), &[(1.0, from)], to));
    }
    for (a, b) in split(t) {
        if let (Some((v, p)), Some(to)) = (amount(a), unit(b)) {
            if p[0].1.kind == to.kind {
                return Some(turned(p[0].0, v, &p, to));
            }
        }
    }
    let (v, p) = amount(t)?;
    // Without a unit to turn it into, the one people most often want.
    let u = p[p.len() - 1].1;
    let pairs = [("km", "mi"), ("m", "ft"), ("cm", "in"), ("mm", "in"), ("kg", "lb"), ("g", "oz"), ("°C", "°F"), ("L", "gal"), ("mL", "fl oz"), ("m²", "ft²"), ("ha", "acres"), ("km/h", "mph"), ("km²", "mi²"), ("GB", "GiB"), ("MB", "MiB"), ("L/100km", "mpg"), ("bar", "psi"), ("kW", "hp"), ("kcal", "kJ"), ("°", "rad"), ("cups", "mL"), ("tbsp", "mL"), ("tsp", "mL"), ("st", "kg"), ("h", "min"), ("min", "s"), ("days", "h"), ("weeks", "days"), ("TB", "TiB"), ("Mbps", "MB/s"), ("Gbps", "MB/s"), ("K", "°C")];
    let to = if p.len() > 1 && u.kind == "Length" { "cm" } else { pairs.iter().find_map(|(a, b)| if *a == u.sign { Some(*b) } else if *b == u.sign { Some(*a) } else { None }).unwrap_or(UNITS.iter().find(|o| o.kind == u.kind && o.sign != u.sign)?.sign) };
    Some(turned(p[0].0, v, &p, unit(to)?))
}

fn turned(first: f64, base: f64, from: &[(f64, &'static Unit)], to: &'static Unit) -> Answer {
    let v = to.back(base);
    let asked = if from.len() == 1 { from[0].1.write(first) } else { from.iter().map(|p| p.1.write(p.0)).collect::<Vec<_>>().join(" ") };
    let mut a = say(asked, to.write(v), plain(neat(v)), to.kind);
    // Feet and inches, hours and minutes.
    let two = |big: f64, small: f64, names: (&str, &str)| {
        let whole = (v * to.size / big + 1e-9).floor();
        let rest = neat((v * to.size - whole * big) / small);
        (whole >= 1.0 && rest > 1e-6).then(|| format!("{} {} {} {}", number(whole), names.0, number((rest * 100.0).round() / 100.0), names.1))
    };
    let mixed = match to.sign {
        "ft" | "in" => two(0.3048, 0.0254, ("ft", "in")),
        "h" => two(3600.0, 60.0, ("h", "min")),
        "min" => two(60.0, 1.0, ("min", "s")),
        "days" => two(86400.0, 3600.0, ("days", "h")),
        "years" => two(31556952.0, 86400.0, ("years", "days")),
        "weeks" => two(604800.0, 86400.0, ("weeks", "days")),
        "st" => two(6.35029318, 0.45359237, ("st", "lb")),
        _ => None,
    };
    if let Some(m) = mixed {
        a.forms.push(("Mixed".into(), m));
    }
    for u in UNITS.iter().filter(|u| u.kind == to.kind && u.sign != to.sign && from.iter().all(|p| p.1.sign != u.sign)) {
        let v = u.back(base);
        if a.forms.len() < 8 && (to.kind == "Temperature" || v.abs() >= 1e-4 && v.abs() < 1e10) {
            let mut n = u.name.to_string();
            n[..1].make_ascii_uppercase();
            a.forms.push((n, u.write(v)));
        }
    }
    a
}
