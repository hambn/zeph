//! What colours are meant by the numbers in a document.

use crate::func::Func;
use engine::files::pdf::{Dict, File, Obj};
use std::cell::RefCell;
use std::rc::Rc;

pub enum Space {
    Gray,
    Rgb,
    /// The same, but by how much light there is.
    Lit([f32; 3]),
    Cmyk,
    /// How far a and b go.
    Lab([f32; 4]),
    /// A list of them, to be named by number.
    List(Vec<u32>),
    /// Inks of their own, said in terms of another space.
    Ink {
        n: usize,
        like: Rc<Space>,
        how: Func,
        last: RefCell<(Vec<f32>, u32)>,
    },
    /// Nothing is drawn with it.
    None(usize),
    /// Patterns, some of which take a colour.
    Pattern(Option<Rc<Space>>),
}

pub fn solid(r: f32, g: f32, b: f32) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    0xff00_0000 | q(r) << 16 | q(g) << 8 | q(b)
}

/// The number that stands for so much light.
fn seen(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

/// What the four inks give when each is there in full or not at all, by which
/// of them are: cyan, magenta, yellow and black, from the lowest bit.
const INKS: [[u8; 3]; 16] = [
    [255, 255, 255],
    [0, 174, 239],
    [236, 0, 140],
    [46, 49, 146],
    [255, 242, 0],
    [0, 166, 81],
    [237, 28, 36],
    [54, 54, 57],
    [35, 31, 32],
    [0, 15, 36],
    [36, 0, 0],
    [0, 0, 2],
    [28, 26, 0],
    [0, 19, 0],
    [34, 0, 0],
    [0, 0, 0],
];

pub fn cmyk(v: [f32; 4]) -> u32 {
    let mut a = [0f32; 3];
    let v = v.map(|v| v.clamp(0.0, 1.0));
    for (i, c) in INKS.iter().enumerate() {
        let mut k = 1.0;
        for (b, v) in v.iter().enumerate() {
            k *= if i >> b & 1 == 1 { *v } else { 1.0 - v };
        }
        if k > 0.0 {
            (0..3).for_each(|j| a[j] += k * c[j] as f32);
        }
    }
    solid(a[0] / 255.0, a[1] / 255.0, a[2] / 255.0)
}

impl Space {
    pub fn read(f: &File, o: Option<&Obj>, with: &Dict, deep: usize) -> Option<Rc<Space>> {
        if deep > 6 {
            return None;
        }
        let simple = |n: &str| {
            Some(Rc::new(match n {
                "DeviceGray" | "G" | "CalGray" => Space::Gray,
                "DeviceRGB" | "RGB" | "CalRGB" => Space::Rgb,
                "DeviceCMYK" | "CMYK" | "CalCMYK" => Space::Cmyk,
                "Pattern" => Space::Pattern(None),
                _ => return None,
            }))
        };
        let v = match f.real(o)? {
            Obj::Name(n) => {
                return simple(&n).or_else(|| Space::read(f, f.dict(with.get("ColorSpace"))?.get(&n), with, deep + 1));
            }
            Obj::List(v) => v,
            _ => return None,
        };
        let name = f.real(v.first())?;
        let other = |i: usize| Space::read(f, v.get(i), with, deep + 1);
        Some(Rc::new(match name.name()? {
            "ICCBased" => {
                let Some(Obj::Ref(id)) = v.get(1) else { return None };
                let d = f.packed(*id)?.dict;
                return match f.number(d.get("N"))? as i32 {
                    1 => simple("G"),
                    4 => simple("CMYK"),
                    _ if d.get("Alternate").is_some_and(|a| matches!(f.real(Some(a)), Some(Obj::List(v)) if v.first().and_then(Obj::name) == Some("Lab"))) => {
                        Space::read(f, d.get("Alternate"), with, deep + 1)
                    }
                    _ => simple("RGB"),
                };
            }
            "CalRGB" => match f.dict(v.get(1)).and_then(|d| <[f32; 3]>::try_from(f.numbers(d.get("Gamma"))?).ok()) {
                // Those near to 2.2 are as good as the usual one.
                Some(g @ [a, ..]) if a < 1.5 => Space::Lit(g),
                _ => Space::Rgb,
            },
            "Lab" => {
                let d = f.dict(v.get(1))?;
                let get = |k: &str| f.numbers(d.get(k)).unwrap_or_default();
                Space::Lab(get("Range").try_into().unwrap_or([-100.0, 100.0, -100.0, 100.0]))
            }
            "Indexed" | "I" => {
                let (base, most) = (other(1)?, (f.number(v.get(2))? as usize).min(255));
                let data = match v.get(3)? {
                    Obj::Ref(id) => match f.real(v.get(3))? {
                        Obj::Text(t) => t,
                        _ => f.stream(*id)?.1,
                    },
                    Obj::Text(t) => t.clone(),
                    _ => return None,
                };
                let n = base.n();
                let range = base.range(8);
                let one = |i: usize| {
                    let c: Vec<f32> =
                        (0..n).map(|k| range[k * 2] + data.get(i * n + k).copied().unwrap_or(0) as f32 / 255.0 * (range[k * 2 + 1] - range[k * 2])).collect();
                    base.color(&c)
                };
                Space::List((0..=most).map(one).collect())
            }
            "Separation" | "DeviceN" => {
                let names = match f.real(v.get(1))? {
                    Obj::List(l) => l,
                    n => vec![n],
                };
                if names.is_empty() || names.len() > 32 {
                    return None;
                }
                if names.iter().all(|n| n.name() == Some("None")) {
                    Space::None(names.len())
                } else {
                    Space::Ink { n: names.len(), like: other(2)?, how: Func::read(f, v.get(3))?, last: Default::default() }
                }
            }
            "Pattern" => Space::Pattern(other(1)),
            n => return simple(n),
        }))
    }

    /// How many numbers make a colour.
    pub fn n(&self) -> usize {
        match self {
            Space::Gray | Space::List(_) => 1,
            Space::Rgb | Space::Lit(_) | Space::Lab(_) => 3,
            Space::Cmyk => 4,
            Space::Ink { n, .. } | Space::None(n) => *n,
            Space::Pattern(s) => s.as_ref().map_or(0, |s| s.n()),
        }
    }

    /// From where to where each of them goes, for pictures with so many bits.
    pub fn range(&self, bits: usize) -> Vec<f32> {
        match self {
            Space::List(_) => vec![0.0, ((1u32 << bits) - 1) as f32],
            Space::Lab(r) => vec![0.0, 100.0, r[0], r[1], r[2], r[3]],
            _ => [0.0, 1.0].repeat(self.n()),
        }
    }

    /// The colour that is there before one is chosen.
    pub fn first(&self) -> Vec<f32> {
        match self {
            Space::Cmyk => vec![0.0, 0.0, 0.0, 1.0],
            Space::Ink { n, .. } => vec![1.0; *n],
            _ => vec![0.0; self.n()],
        }
    }

    pub fn color(&self, v: &[f32]) -> u32 {
        let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
        match self {
            Space::Gray => solid(at(0), at(0), at(0)),
            Space::Rgb => solid(at(0), at(1), at(2)),
            Space::Lit(g) => {
                let c = |i: usize| seen(at(i).clamp(0.0, 1.0).powf(g[i]));
                solid(c(0), c(1), c(2))
            }
            Space::Cmyk => cmyk([at(0), at(1), at(2), at(3)]),
            Space::Lab(r) => {
                let l = (at(0).clamp(0.0, 100.0) + 16.0) / 116.0;
                let g = |t: f32| if t > 6.0 / 29.0 { t * t * t } else { 108.0 / 841.0 * (t - 4.0 / 29.0) };
                // White is white, whatever light it was seen in.
                let (x, y, z) = (0.9505 * g(l + at(1).clamp(r[0], r[1]) / 500.0), g(l), 1.089 * g(l - at(2).clamp(r[2], r[3]) / 200.0));
                solid(seen(3.2406 * x - 1.5372 * y - 0.4986 * z), seen(-0.9689 * x + 1.8758 * y + 0.0415 * z), seen(0.0557 * x - 0.204 * y + 1.057 * z))
            }
            Space::List(l) => l.get(at(0).max(0.0) as usize).or(l.last()).copied().unwrap_or(0),
            Space::Ink { like, how, last, .. } => {
                let mut last = last.borrow_mut();
                if last.0 != v || last.1 == 0 {
                    let mut out = Vec::with_capacity(4);
                    how.eval(v, &mut out);
                    *last = (v.to_vec(), like.color(&out));
                }
                last.1
            }
            Space::None(_) | Space::Pattern(_) => 0,
        }
    }
}
