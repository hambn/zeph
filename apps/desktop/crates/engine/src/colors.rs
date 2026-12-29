//! Reading, writing and comparing colours.

/// Red, green and blue from 0 to 1, and how solid it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shade {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

#[rustfmt::skip]
const NAMES: &[(&str, u32)] = &[
    ("AliceBlue",0xf0f8ff),("AntiqueWhite",0xfaebd7),("Aqua",0x00ffff),("Aquamarine",0x7fffd4),("Azure",0xf0ffff),("Beige",0xf5f5dc),("Bisque",0xffe4c4),("Black",0x000000),
    ("BlanchedAlmond",0xffebcd),("Blue",0x0000ff),("BlueViolet",0x8a2be2),("Brown",0xa52a2a),("BurlyWood",0xdeb887),("CadetBlue",0x5f9ea0),("Chartreuse",0x7fff00),("Chocolate",0xd2691e),
    ("Coral",0xff7f50),("CornflowerBlue",0x6495ed),("Cornsilk",0xfff8dc),("Crimson",0xdc143c),("Cyan",0x00ffff),("DarkBlue",0x00008b),("DarkCyan",0x008b8b),("DarkGoldenrod",0xb8860b),
    ("DarkGray",0xa9a9a9),("DarkGreen",0x006400),("DarkKhaki",0xbdb76b),("DarkMagenta",0x8b008b),("DarkOliveGreen",0x556b2f),("DarkOrange",0xff8c00),("DarkOrchid",0x9932cc),("DarkRed",0x8b0000),
    ("DarkSalmon",0xe9967a),("DarkSeaGreen",0x8fbc8f),("DarkSlateBlue",0x483d8b),("DarkSlateGray",0x2f4f4f),("DarkTurquoise",0x00ced1),("DarkViolet",0x9400d3),("DeepPink",0xff1493),("DeepSkyBlue",0x00bfff),
    ("DimGray",0x696969),("DodgerBlue",0x1e90ff),("FireBrick",0xb22222),("FloralWhite",0xfffaf0),("ForestGreen",0x228b22),("Fuchsia",0xff00ff),("Gainsboro",0xdcdcdc),("GhostWhite",0xf8f8ff),
    ("Gold",0xffd700),("Goldenrod",0xdaa520),("Gray",0x808080),("Green",0x008000),("GreenYellow",0xadff2f),("Honeydew",0xf0fff0),("HotPink",0xff69b4),("IndianRed",0xcd5c5c),
    ("Indigo",0x4b0082),("Ivory",0xfffff0),("Khaki",0xf0e68c),("Lavender",0xe6e6fa),("LavenderBlush",0xfff0f5),("LawnGreen",0x7cfc00),("LemonChiffon",0xfffacd),("LightBlue",0xadd8e6),
    ("LightCoral",0xf08080),("LightCyan",0xe0ffff),("LightGoldenrodYellow",0xfafad2),("LightGray",0xd3d3d3),("LightGreen",0x90ee90),("LightPink",0xffb6c1),("LightSalmon",0xffa07a),("LightSeaGreen",0x20b2aa),
    ("LightSkyBlue",0x87cefa),("LightSlateGray",0x778899),("LightSteelBlue",0xb0c4de),("LightYellow",0xffffe0),("Lime",0x00ff00),("LimeGreen",0x32cd32),("Linen",0xfaf0e6),("Magenta",0xff00ff),
    ("Maroon",0x800000),("MediumAquamarine",0x66cdaa),("MediumBlue",0x0000cd),("MediumOrchid",0xba55d3),("MediumPurple",0x9370db),("MediumSeaGreen",0x3cb371),("MediumSlateBlue",0x7b68ee),("MediumSpringGreen",0x00fa9a),
    ("MediumTurquoise",0x48d1cc),("MediumVioletRed",0xc71585),("MidnightBlue",0x191970),("MintCream",0xf5fffa),("MistyRose",0xffe4e1),("Moccasin",0xffe4b5),("NavajoWhite",0xffdead),("Navy",0x000080),
    ("OldLace",0xfdf5e6),("Olive",0x808000),("OliveDrab",0x6b8e23),("Orange",0xffa500),("OrangeRed",0xff4500),("Orchid",0xda70d6),("PaleGoldenrod",0xeee8aa),("PaleGreen",0x98fb98),
    ("PaleTurquoise",0xafeeee),("PaleVioletRed",0xdb7093),("PapayaWhip",0xffefd5),("PeachPuff",0xffdab9),("Peru",0xcd853f),("Pink",0xffc0cb),("Plum",0xdda0dd),("PowderBlue",0xb0e0e6),
    ("Purple",0x800080),("RebeccaPurple",0x663399),("Red",0xff0000),("RosyBrown",0xbc8f8f),("RoyalBlue",0x4169e1),("SaddleBrown",0x8b4513),("Salmon",0xfa8072),("SandyBrown",0xf4a460),
    ("SeaGreen",0x2e8b57),("Seashell",0xfff5ee),("Sienna",0xa0522d),("Silver",0xc0c0c0),("SkyBlue",0x87ceeb),("SlateBlue",0x6a5acd),("SlateGray",0x708090),("Snow",0xfffafa),
    ("SpringGreen",0x00ff7f),("SteelBlue",0x4682b4),("Tan",0xd2b48c),("Teal",0x008080),("Thistle",0xd8bfd8),("Tomato",0xff6347),("Turquoise",0x40e0d0),("Violet",0xee82ee),
    ("Wheat",0xf5deb3),("White",0xffffff),("WhiteSmoke",0xf5f5f5),("Yellow",0xffff00),("YellowGreen",0x9acd32),
];

fn linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn curved(c: f64) -> f64 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn spaced(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_uppercase() && !o.is_empty() {
            o.push(' ');
            o.push(c.to_ascii_lowercase());
        } else {
            o.push(c);
        }
    }
    o
}

impl Shade {
    pub fn rgb(v: u32) -> Shade {
        let c = |s: u32| (v >> s & 255) as f64 / 255.0;
        Shade { r: c(16), g: c(8), b: c(0), a: 1.0 }
    }

    fn of(r: f64, g: f64, b: f64) -> Shade {
        let c = |v: f64| v.clamp(0.0, 1.0);
        Shade { r: c(r), g: c(g), b: c(b), a: 1.0 }
    }

    pub fn code(&self) -> u32 {
        let c = |v: f64| (v * 255.0).round() as u32;
        c(self.r) << 16 | c(self.g) << 8 | c(self.b)
    }

    /// A colour in any of the ways people write one.
    pub fn read(text: &str) -> Option<Shade> {
        let t = text.trim().trim_end_matches(';').to_lowercase();
        if let Some(h) = t.strip_prefix('#') {
            return Shade::hex(h);
        }
        if let Some((f, rest)) = t.split_once('(') {
            let (rest, end) = rest.split_once(')')?;
            if !end.trim().is_empty() {
                return None;
            }
            return Shade::call(f.trim(), rest);
        }
        let plain: String = t.chars().filter(|c| !matches!(c, ' ' | '-')).collect::<String>().replace("grey", "gray");
        NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(&plain)).map(|n| Shade::rgb(n.1))
    }

    /// The digits of a hex colour, without the sign in front.
    pub fn hex(h: &str) -> Option<Shade> {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        let wide = |v: u32| [12, 8, 4, 0].iter().fold(0u32, |o, s| o << 8 | (v >> s & 15) * 17);
        let (rgb, a) = match h.len() {
            3 => (wide(v) & 0xffffff, 255),
            4 => (wide(v) >> 8, wide(v) & 255),
            6 => (v, 255),
            8 => (v >> 8, v & 255),
            _ => return None,
        };
        Some(Shade { a: a as f64 / 255.0, ..Shade::rgb(rgb) })
    }

    fn call(f: &str, s: &str) -> Option<Shade> {
        let p: Vec<&str> = s.split([',', ' ', '/']).filter(|p| !p.is_empty()).collect();
        if !(3..=5).contains(&p.len()) {
            return None;
        }
        // A number, and whether it was a percentage.
        let n = |i: usize| -> Option<(f64, bool)> {
            let t = p.get(i)?;
            let (t, pc) = t.strip_suffix('%').map_or((*t, false), |t| (t, true));
            t.trim_end_matches("deg").trim_end_matches('°').parse().ok().map(|v| (v, pc))
        };
        let part = |i: usize, full: f64| n(i).map(|(v, pc)| if pc { v / 100.0 } else { v / full });
        let mut c = match f {
            "rgb" | "rgba" => Shade::of(part(0, 255.0)?, part(1, 255.0)?, part(2, 255.0)?),
            "hsl" | "hsla" => Shade::hsl(n(0)?.0, n(1)?.0 / 100.0, n(2)?.0 / 100.0),
            "hsv" | "hsb" => Shade::hsv(n(0)?.0, n(1)?.0 / 100.0, n(2)?.0 / 100.0),
            "oklch" => {
                let (l, c, h) = (part(0, 1.0)?, n(1)?, n(2)?.0.to_radians());
                let c = if c.1 { c.0 / 100.0 * 0.4 } else { c.0 };
                Shade::oklab(l, c * h.cos(), c * h.sin())
            }
            "oklab" => Shade::oklab(part(0, 1.0)?, n(1)?.0, n(2)?.0),
            "cmyk" => {
                let k = 1.0 - n(3)?.0 / 100.0;
                return Some(Shade::of((1.0 - n(0)?.0 / 100.0) * k, (1.0 - n(1)?.0 / 100.0) * k, (1.0 - n(2)?.0 / 100.0) * k));
            }
            _ => return None,
        };
        if let Some(a) = part(3, 1.0) {
            c.a = a.clamp(0.0, 1.0);
        }
        Some(c)
    }

    fn hue(h: f64, c: f64, m: f64) -> Shade {
        let h = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Shade::of(r + m, g + m, b + m)
    }

    pub fn hsl(h: f64, s: f64, l: f64) -> Shade {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        Shade::hue(h, c, l - c / 2.0)
    }

    pub fn hsv(h: f64, s: f64, v: f64) -> Shade {
        Shade::hue(h, v * s, v - v * s)
    }

    pub fn oklab(l: f64, a: f64, b: f64) -> Shade {
        let (x, y, z) = (l + 0.3963377774 * a + 0.2158037573 * b, l - 0.1055613458 * a - 0.0638541728 * b, l - 0.0894841775 * a - 1.2914855480 * b);
        let (x, y, z) = (x * x * x, y * y * y, z * z * z);
        Shade::of(curved(4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z), curved(-1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z), curved(-0.0041960863 * x - 0.7034186147 * y + 1.7076147010 * z))
    }

    pub fn to_oklab(self) -> (f64, f64, f64) {
        let (r, g, b) = (linear(self.r), linear(self.g), linear(self.b));
        let x = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let y = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let z = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
        (0.2104542553 * x + 0.7936177850 * y - 0.0040720468 * z, 1.9779984951 * x - 2.4285922050 * y + 0.4505937099 * z, 0.0259040371 * x + 0.7827717662 * y - 0.8086757660 * z)
    }

    /// Hue in degrees, chroma, and the largest and smallest channel.
    fn wheel(&self) -> (f64, f64, f64, f64) {
        let (hi, lo) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let c = hi - lo;
        let h = if c < 1e-9 {
            0.0
        } else if hi == self.r {
            ((self.g - self.b) / c).rem_euclid(6.0)
        } else if hi == self.g {
            (self.b - self.r) / c + 2.0
        } else {
            (self.r - self.g) / c + 4.0
        };
        (h * 60.0, c, hi, lo)
    }

    pub fn to_hsv(self) -> (f64, f64, f64) {
        let (h, c, hi, _) = self.wheel();
        (h, if hi == 0.0 { 0.0 } else { c / hi }, hi)
    }

    pub fn to_hsl(self) -> (f64, f64, f64) {
        let (h, c, hi, lo) = self.wheel();
        let l = (hi + lo) / 2.0;
        (h, if c < 1e-9 { 0.0 } else { c / (1.0 - (2.0 * l - 1.0).abs()) }, l)
    }

    pub fn to_hex(self) -> String {
        if self.a < 1.0 { format!("#{:06X}{:02X}", self.code(), (self.a * 255.0).round() as u32) } else { format!("#{:06X}", self.code()) }
    }

    /// The colour in every format, with the format's name.
    pub fn formats(&self) -> Vec<(&'static str, String)> {
        let b = |v: f64| (v * 255.0).round() as u32;
        let pc = |v: f64| (v * 100.0).round();
        let tail = |s: &str| if self.a < 1.0 { format!("{s}{}", (self.a * 100.0).round() / 100.0) } else { String::new() };
        let (h, s, l) = self.to_hsl();
        let (hv, sv, v) = self.to_hsv();
        let (ol, oa, ob) = self.to_oklab();
        let chroma = oa.hypot(ob);
        let hue = if chroma < 0.0005 { 0.0 } else { ob.atan2(oa).to_degrees().rem_euclid(360.0) };
        let k = 1.0 - v;
        let ink = |c: f64| if k > 0.999 { 0.0 } else { pc((1.0 - c - k) / (1.0 - k)) };
        let r = |v: f64, d: f64| (v * d).round() / d + 0.0;
        vec![
            ("HEX", self.to_hex()),
            ("RGB", format!("rgb({}, {}, {}{})", b(self.r), b(self.g), b(self.b), tail(", "))),
            ("HSL", format!("hsl({}, {}%, {}%{})", h.round() as u32 % 360, pc(s), pc(l), tail(", "))),
            ("HSV", format!("hsv({}, {}%, {}%)", hv.round() as u32 % 360, pc(sv), pc(v))),
            ("OKLCH", format!("oklch({}% {} {}{})", r(ol * 100.0, 10.0), r(chroma, 1000.0), r(hue, 10.0), tail(" / "))),
            ("OKLab", format!("oklab({}% {} {}{})", r(ol * 100.0, 10.0), r(oa, 1000.0), r(ob, 1000.0), tail(" / "))),
            ("CMYK", format!("cmyk({}%, {}%, {}%, {}%)", ink(self.r), ink(self.g), ink(self.b), pc(k))),
        ]
    }

    /// The nearest colour with a name, and whether it is that very colour.
    pub fn name(&self) -> (String, bool) {
        let me = self.to_oklab();
        let far = |v: u32| {
            let o = Shade::rgb(v).to_oklab();
            (o.0 - me.0).powi(2) + (o.1 - me.1).powi(2) + (o.2 - me.2).powi(2)
        };
        let n = NAMES.iter().min_by(|a, b| far(a.1).total_cmp(&far(b.1))).unwrap_or(&NAMES[0]);
        (spaced(n.0), n.1 == self.code())
    }

    pub fn luminance(&self) -> f64 {
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG's contrast, from 1 to 21.
    pub fn contrast(&self, o: &Shade) -> f64 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// APCA's lightness contrast of this text on that ground, about -108 to 106.
    pub fn apca(&self, on: &Shade) -> f64 {
        let y = |c: &Shade| {
            let y = 0.2126729 * c.r.powf(2.4) + 0.7151522 * c.g.powf(2.4) + 0.0721750 * c.b.powf(2.4);
            if y < 0.022 { y + (0.022 - y).powf(1.414) } else { y }
        };
        let (t, b) = (y(self), y(on));
        if (t - b).abs() < 0.0005 {
            return 0.0;
        }
        let c = if b > t { (b.powf(0.56) - t.powf(0.57)) * 1.14 } else { (b.powf(0.65) - t.powf(0.62)) * 1.14 };
        if c.abs() < 0.1 { 0.0 } else { (c - 0.027 * c.signum()) * 100.0 }
    }

    /// Lighter and darker versions, for a row of swatches.
    pub fn ramp(&self) -> Vec<Shade> {
        let (_, a, b) = self.to_oklab();
        (0..9).map(|i| 0.95 - i as f64 * 0.095).map(|l| {
            let k = 1.0 - (l - 0.6f64).abs() * 0.9;
            Shade::oklab(l, a * k, b * k)
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours() {
        let c = Shade::read("#3f7cf4").unwrap();
        for (_, f) in c.formats() {
            let d = Shade::read(&f).unwrap_or_else(|| panic!("{f}"));
            let far = |a: f64, b: f64| (a - b).abs() < 0.02;
            assert!(far(c.r, d.r) && far(c.g, d.g) && far(c.b, d.b), "{f} {d:?}");
        }
        assert_eq!(Shade::read("rgb(255 0 0 / 50%)").unwrap().to_hex(), "#FF000080");
        assert_eq!(Shade::read("#f80").unwrap().to_hex(), "#FF8800");
        assert_eq!(Shade::read("hsl(120, 100%, 25%)").unwrap().to_hex(), "#008000");
        assert_eq!(Shade::read("sky blue").unwrap().name(), ("Sky blue".into(), true));
        assert_eq!(NAMES.len(), 141);
        let (w, b) = (Shade::rgb(0xffffff), Shade::rgb(0));
        assert!((w.contrast(&b) - 21.0).abs() < 1e-9);
        assert!((b.apca(&w) - 106.04).abs() < 0.1 && (w.apca(&b) + 107.88).abs() < 0.1);
        assert_eq!(Shade::rgb(0xff0000).formats()[4].1, "oklch(62.8% 0.258 29.2)");
        assert!(Shade::read("firefox").is_none() && Shade::read("#12").is_none() && Shade::read("f(1,2,3)").is_none());
    }
}
