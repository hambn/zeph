//! The fonts of a document: which glyph a code means, and how far it goes on.

use crate::With;
use crate::library::{Library, Look};
use engine::files::pdf::{Dict, File, Obj, Reader, letter};
use paint::font::Font;
use paint::font::cff::Outlines;
use paint::font::names::standard;
use paint::path::{Matrix, Path};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The most things that one table of a font says.
const MOST: usize = 1 << 18;

/// No glyph at all.
const NONE: u16 = u16::MAX;

enum Shape {
    True(Font),
    Post(Outlines),
    /// Fonts of the system.
    Like(Vec<Rc<Font>>),
    /// Each glyph is a small page.
    Drawn,
}

/// How glyphs that are small pages are to be drawn.
pub struct Drawn {
    pub matrix: Matrix,
    pub with: Option<Rc<With>>,
    pages: HashMap<u32, u32>,
}

/// How the bytes of a text become codes, and those numbers.
#[derive(Default)]
struct Codes {
    /// Lengths, and which codes have them.
    long: Vec<(usize, u32, u32)>,
    ranges: Vec<(u32, u32, u32)>,
    /// What the codes are, for a font that isn't in the document.
    are: Are,
}

/// What codes of two bytes stand for.
#[derive(Default, Clone, Copy, PartialEq)]
enum Are {
    #[default]
    Unknown,
    /// Letters as everybody numbers them.
    Letters,
    /// Glyphs of the font that the document was written with. Those of nearly
    /// every font for Windows begin alike.
    Glyphs,
    /// Numbers of a collection of signs for Chinese, Japanese or Korean, all of
    /// which begin alike.
    Signs,
}

impl Are {
    fn letter(self, code: u32) -> Option<char> {
        match self {
            Are::Unknown => None,
            Are::Letters => char::from_u32(code),
            Are::Glyphs => char::from_u32(code.wrapping_add(29)).filter(|c| ('!'..='~').contains(c)),
            Are::Signs => char::from_u32(code.wrapping_add(31)).filter(|c| ('!'..='~').contains(c)),
        }
    }
}

pub struct Face {
    shape: Shape,
    pub drawn: Option<Drawn>,
    codes: Option<Codes>,
    /// From above to below.
    pub upright: bool,
    /// For fonts with one byte for a letter: the font, and the glyph in it.
    glyphs: Vec<(u8, u16)>,
    /// From the numbers of a document to those of the font.
    turned: Option<Vec<u8>>,
    /// The system has the very font that isn't in the document.
    very: bool,
    /// The letters, for a font that isn't in the document.
    said: HashMap<u32, char>,
    widths: HashMap<u32, f32>,
    width: Option<f32>,
    paths: RefCell<HashMap<(u8, u16), Rc<Path>>>,
}

/// One letter of a text.
pub struct Letter {
    pub code: u32,
    pub glyph: Option<(u8, u16)>,
    pub width: f32,
    /// A blank that is made wider with the others.
    pub blank: bool,
    /// How much wider it is to be drawn.
    pub stretch: f32,
}

const MAC: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{a0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄¤‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{f8ff}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";
/// What fonts for Windows have after those.
const MORE: &str = "ŁłŠšŽž¦ÐðÝýÞþ−×¹²³½¼¾₣ĞğİŞşĆćČčđ";
const WIN: &str = "€•‚ƒ„…†‡ˆ‰Š‹Œ•Ž••‘’“”•–—˜™š›œ•žŸ";
const SYMBOL: &str = concat!(
    " !∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼",
    "                                  ",
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ 〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭ "
);
const DINGBATS: &str = concat!(
    " ✁✂✃✄☎✆✇✈✉☛☞✌✍✎✏✐✑✒✓✔✕✖✗✘✙✚✛✜✝✞✟✠✡✢✣✤✥✦✧★✩✪✫✬✭✮✯✰✱✲✳✴✵✶✷✸✹✺✻✼✽✾✿❀❁❂❃❄❅❆❇❈❉❊❋●❍■❏❐❑❒▲▼◆❖◗❘❙❚❛❜❝❞",
    "                                  ",
    "❡❢❣❤❥❦❧♣♦♥♠①②③④⑤⑥⑦⑧⑨⑩❶❷❸❹❺❻❼❽❾❿➀➁➂➃➄➅➆➇➈➉➊➋➌➍➎➏➐➑➒➓➔→↔↕➘➙➚➛➜➝➞➟➠➡➢➣➤➥➦➧➨➩➪➫➬➭➮➯ ➱➲➳➴➵➶➷➸➹➺➻➼➽➾ "
);

/// The letters of the usual ways to number them.
#[derive(Clone, Copy, PartialEq)]
enum Usual {
    Standard,
    Win,
    Mac,
    Symbol,
    Dingbats,
}

impl Usual {
    fn letter(self, code: u8) -> Option<char> {
        let of = |t: &str, from: u8| t.chars().nth(code.checked_sub(from)? as usize).filter(|c| *c != ' ' || code == 32);
        match self {
            Usual::Standard => letter(standard(code)),
            Usual::Symbol => of(SYMBOL, 32),
            Usual::Dingbats => of(DINGBATS, 32),
            _ if code < 32 => None,
            Usual::Mac if code > 127 => of(MAC, 128),
            Usual::Win if (128..160).contains(&code) => of(WIN, 128),
            Usual::Win if code == 0xad => Some('-'),
            _ => Some(code as char),
        }
    }
}

/// The number that a letter has among the names that every font shares.
fn shared(l: char) -> Option<usize> {
    if (' '..='~').contains(&l) {
        return Some(l as usize - 29);
    }
    MAC.chars().chain(MORE.chars()).position(|m| m == l).map(|i| i + 98)
}

/// "g12" and others that are nothing but a number.
fn numbered(name: &str) -> Option<u16> {
    let n = ["glyph", "index", "cid", "gid", "g", "G"].iter().find_map(|p| name.strip_prefix(p))?;
    n.parse().ok()
}

impl Codes {
    fn read(f: &File, o: Option<&Obj>, deep: usize) -> Option<(Codes, bool)> {
        match f.real(o)? {
            Obj::Name(n) => {
                let up = n.ends_with("-V");
                let mut c = Codes { long: vec![(2, 0, 0xffff)], ..Codes::default() };
                if n.starts_with("Identity") {
                    c.ranges.push((0, 0xffff, 0));
                } else {
                    // The others would take long tables of their own. Plain letters come in the
                    // same order in all of them, and most take a byte.
                    if n.starts_with("Uni") {
                        c.are = Are::Letters;
                    } else if n.contains("RKSJ") {
                        c.long = vec![(1, 0, 0x80), (1, 0xa0, 0xdf), (2, 0x8140, 0x9ffc), (2, 0xe040, 0xfcfc)];
                    } else if ["EUC", "GBK", "B5", "UHC", "HK"].iter().any(|k| n.contains(k)) {
                        c.long = vec![(1, 0, 0x80), (2, 0x8140, 0xfefe)];
                    }
                    c.ranges.push((0x20, 0x7e, 1));
                    c.ranges.push((0x7f, 0xffff, u32::MAX >> 1));
                }
                Some((c, up))
            }
            Obj::Dict(d) => {
                let Some(Obj::Ref(id)) = o else { return None };
                let mut c = match d.get("UseCMap") {
                    Some(u) if deep < 4 => Codes::read(f, Some(u), deep + 1).map_or_else(Codes::default, |c| c.0),
                    _ => Codes::default(),
                };
                let up = f.number(d.get("WMode")) == Some(1.0);
                c.parse(&f.stream(*id)?.1);
                if c.long.is_empty() {
                    c.long.push((2, 0, 0xffff));
                }
                Some((c, up))
            }
            _ => None,
        }
    }

    fn parse(&mut self, b: &[u8]) {
        let code = |b: &[u8]| b.iter().take(4).fold(0u32, |n, c| n << 8 | *c as u32);
        let mut had: Vec<Obj> = Vec::new();
        let mut r = Reader::new(b);
        while let Some(o) = r.next(false, 0) {
            let Obj::Word(w) = &o else {
                if had.len() < MOST {
                    had.push(o);
                }
                continue;
            };
            match w.as_str() {
                "endcodespacerange" => self.long.extend(had.chunks_exact(2).filter_map(|p| match p {
                    [Obj::Text(a), Obj::Text(b)] if (1..=4).contains(&a.len()) => Some((a.len(), code(a), code(b))),
                    _ => None,
                })),
                "endcidrange" => self.ranges.extend(had.chunks_exact(3).filter_map(|p| match p {
                    [Obj::Text(a), Obj::Text(b), Obj::Number(n)] => Some((code(a), code(b), *n as u32)),
                    _ => None,
                })),
                "endcidchar" => self.ranges.extend(had.chunks_exact(2).filter_map(|p| match p {
                    [Obj::Text(a), Obj::Number(n)] => Some((code(a), code(a), *n as u32)),
                    _ => None,
                })),
                _ => {}
            }
            had.clear();
            self.long.truncate(1000);
            if self.ranges.len() > 100_000 {
                break;
            }
        }
        self.ranges.sort_by_key(|r| r.0);
    }

    fn number(&self, code: u32) -> u32 {
        let i = self.ranges.partition_point(|r| r.0 <= code);
        self.ranges[..i].iter().rev().take(8).find(|r| code <= r.1).map_or(0, |r| r.2.wrapping_add(code - r.0))
    }

    /// The next code, and how many bytes it takes.
    fn next(&self, b: &[u8]) -> (u32, usize) {
        let mut code = 0;
        for n in 1..=b.len().min(4) {
            code = code << 8 | b[n - 1] as u32;
            // Each of its bytes has to be within bounds of its own.
            let fits = |lo: u32, hi: u32| (0..n).all(|i| (lo >> (i * 8) & 255..=hi >> (i * 8) & 255).contains(&(code >> (i * 8) & 255)));
            if self.long.iter().any(|l| l.0 == n && fits(l.1, l.2)) {
                return (code, n);
            }
        }
        let n = self.long.iter().map(|l| l.0).min().unwrap_or(1).min(b.len());
        (b[..n].iter().fold(0, |c, b| c << 8 | *b as u32), n)
    }
}

/// What is in the document of a font.
fn embedded(f: &File, about: &Dict) -> Option<Shape> {
    let id = ["FontFile", "FontFile2", "FontFile3"].iter().find_map(|k| if let Some(Obj::Ref(id)) = about.get(k) { Some(*id) } else { None })?;
    let data = f.stream(id)?.1;
    if data.starts_with(b"%!") || data.first() == Some(&0x80) {
        return Outlines::type1(&data).map(Shape::Post);
    }
    if data.starts_with(b"OTTO") || (data.first() == Some(&1) && data.get(1).is_some_and(|b| *b < 8) && data.get(1..4) != Some(&[0, 0, 0])) {
        return Outlines::cff(data).map(Shape::Post);
    }
    if data.windows(5).take(4096).any(|w| w == b"eexec") {
        return Outlines::type1(&data).map(Shape::Post);
    }
    Font::bare(data).map(Shape::True)
}

impl Face {
    pub fn read(f: &File, d: &Dict, library: &Library) -> Face {
        let kind = f.real(d.get("Subtype")).and_then(|o| o.name().map(String::from)).unwrap_or_default();
        let mut face = Face {
            shape: Shape::Like(Vec::new()),
            drawn: None,
            codes: None,
            upright: false,
            glyphs: Vec::new(),
            turned: None,
            very: false,
            said: HashMap::new(),
            widths: HashMap::new(),
            width: None,
            paths: Default::default(),
        };
        if kind == "Type0" {
            face.wide(f, d, library);
        } else {
            face.simple(f, d, &kind, library);
        }
        face
    }

    fn look(f: &File, about: &Dict) -> Look {
        let flags = f.number(about.get("Flags")).unwrap_or(0.0) as u32;
        let heavy = f.number(about.get("StemV")).is_some_and(|s| s > 140.0) || f.number(about.get("FontWeight")).is_some_and(|w| w > 600.0);
        Look { bold: flags >> 18 & 1 == 1 || heavy, italic: flags >> 6 & 1 == 1, serif: flags >> 1 & 1 == 1, mono: flags & 1 == 1 }
    }

    fn simple(&mut self, f: &File, d: &Dict, kind: &str, library: &Library) {
        let about = f.dict(d.get("FontDescriptor")).unwrap_or_default();
        let name = f.real(d.get("BaseFont")).and_then(|o| o.name().map(String::from)).unwrap_or_default();
        let first = f.number(d.get("FirstChar")).unwrap_or(0.0) as u32;
        let mut scale = 0.001;
        // How its letters are numbered, and what is different from that.
        let usual = |n: Option<&str>| match n? {
            "WinAnsiEncoding" => Some(Usual::Win),
            "MacRomanEncoding" => Some(Usual::Mac),
            "StandardEncoding" => Some(Usual::Standard),
            _ => None,
        };
        // Some name one that is for other kinds of fonts.
        let encoding = f.real(d.get("Encoding")).filter(|e| e.name().is_none_or(|n| usual(Some(n)).is_some()));
        let mut base = None;
        let mut names: HashMap<u8, String> = HashMap::new();
        match &encoding {
            Some(Obj::Name(n)) => base = usual(Some(n)),
            Some(Obj::Dict(e)) => {
                base = usual(f.real(e.get("BaseEncoding")).as_ref().and_then(Obj::name));
                let mut at = 0u32;
                for o in f.list(e.get("Differences")).unwrap_or_default().iter().take(1000) {
                    match f.real(Some(o)) {
                        Some(Obj::Number(n)) => at = n as u32,
                        Some(Obj::Name(n)) => {
                            if at < 256 {
                                names.insert(at as u8, n);
                            }
                            at = at.saturating_add(1);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if kind == "Type3" {
            let m = f.numbers(d.get("FontMatrix")).and_then(|m| m.try_into().ok()).unwrap_or([0.001, 0.0, 0.0, 0.001, 0.0, 0.0]);
            scale = Matrix(m).apply(paint::path::pt(1.0, 0.0)).x - m[4];
            let all = f.dict(d.get("CharProcs")).unwrap_or_default();
            let page = |n: &String| if let Some(Obj::Ref(id)) = all.get(n) { Some(*id) } else { None };
            self.drawn = Some(Drawn {
                matrix: Matrix(m),
                with: f.dict(d.get("Resources")).map(|d| Rc::new(With::new(d))),
                pages: names.iter().filter_map(|(c, n)| Some((*c as u32, page(n)?))).collect(),
            });
            self.shape = Shape::Drawn;
        }
        if let Some(w) = f.list(d.get("Widths")) {
            self.widths = w.iter().take(256).enumerate().map(|(i, w)| (first.saturating_add(i as u32), f.number(Some(w)).unwrap_or(0.0) * scale)).collect();
            self.width = Some(f.number(about.get("MissingWidth")).unwrap_or(0.0) * scale);
        }
        if kind == "Type3" {
            return;
        }
        let symbols = f.number(about.get("Flags")).unwrap_or(0.0) as u32 & 4 != 0;
        let own = embedded(f, &about);
        let of = |c: u8, base: Usual| names.get(&c).map_or_else(|| base.letter(c), |n| letter(n));
        self.glyphs = match &own {
            Some(Shape::Post(o)) => {
                let letters: HashMap<char, u16> = o.names().filter(|n| !n.0.contains('.')).filter_map(|(n, g)| Some((letter(n)?, g))).collect();
                let by_letter = |c: char| letters.get(&c).or_else(|| letters.get(&if c == '\u{a0}' { ' ' } else { c })).copied();
                let glyph = |c: u8| match (names.get(&c), base) {
                    (Some(n), _) => o.named(n).or_else(|| by_letter(letter(n)?)).unwrap_or(NONE),
                    (None, Some(b)) => b.letter(c).and_then(by_letter).unwrap_or(NONE),
                    _ if o.names().next().is_none() => c as u16,
                    _ => Some(o.coded(c)).filter(|g| *g > 0).unwrap_or(NONE),
                };
                (0..=255).map(|c| (0, glyph(c))).collect()
            }
            Some(Shape::True(t)) => {
                let (signs, letters, mac) = (t.has_codes(3, 0), t.has_codes(3, 1), t.has_codes(1, 0));
                let any = |v: &[u16]| v.iter().copied().find(|g| *g > 0);
                let as_code = |c: u8| {
                    let n = c as u32;
                    any(&[t.coded(3, 0, n), t.coded(3, 0, 0xf000 + n), t.coded(3, 0, 0xf100 + n), t.coded(1, 0, n), t.coded_anywhere(n)])
                };
                let as_letter = |c: u8| {
                    let l = of(c, base.unwrap_or(if encoding.is_some() { Usual::Standard } else { Usual::Win }));
                    let from = l.map_or(0, |l| {
                        let old = if (l as u32) < 128 { Some(l as u32) } else { MAC.chars().position(|m| m == l).map(|i| i as u32 + 128) };
                        any(&[t.coded(3, 1, l as u32), t.coded(0, 3, l as u32), old.map_or(0, |o| t.coded(1, 0, o))]).unwrap_or(0)
                    });
                    any(&[from])
                        .or_else(|| t.shared(shared(l?)?))
                        .or_else(|| t.named(names.get(&c)?))
                        .or_else(|| numbered(names.get(&c)?).filter(|g| (*g as usize) < t.glyphs))
                        .or_else(|| t.named(standard(c)).filter(|_| !names.contains_key(&c) && base.is_none()))
                };
                let glyph = |c: u8| {
                    let g = if (symbols && signs) || encoding.is_none() { as_code(c).or_else(|| as_letter(c)) } else { as_letter(c).or_else(|| as_code(c)) };
                    // One without any table of codes.
                    g.unwrap_or(if signs || letters || mac { 0 } else { c as u16 })
                };
                (0..=255).map(|c| (0, glyph(c))).collect()
            }
            _ => {
                let plain = name.split_once('+').map_or(&name[..], |n| n.1);
                let base = match plain {
                    n if n.starts_with("Symbol") => Usual::Symbol,
                    n if n.contains("Dingbats") => Usual::Dingbats,
                    _ => base.unwrap_or(Usual::Standard),
                };
                let mut fonts: Vec<Rc<Font>> = library.find(plain, Face::look(f, &about)).into_iter().collect();
                self.say(f, d);
                let said = &self.said;
                let all = (0..=255).map(|c| match of(c, base).or_else(|| said.get(&(c as u32)).copied()) {
                    Some(l) if l >= ' ' => like(&mut fonts, l, library).unwrap_or((0, NONE)),
                    _ => (0, NONE),
                });
                let all = all.collect();
                self.shape = Shape::Like(fonts);
                all
            }
        };
        if let Some(own) = own {
            self.shape = own;
        }
    }

    fn wide(&mut self, f: &File, d: &Dict, library: &Library) {
        let inner = f.list(d.get("DescendantFonts")).and_then(|v| f.dict(v.first())).unwrap_or_default();
        let about = f.dict(inner.get("FontDescriptor")).unwrap_or_default();
        let (mut codes, up) =
            Codes::read(f, d.get("Encoding"), 0).unwrap_or((Codes { long: vec![(2, 0, 0xffff)], ranges: vec![(0, 0xffff, 0)], are: Are::Unknown }, false));
        self.upright = up;
        self.width = Some(f.number(inner.get("DW")).unwrap_or(1000.0) / 1000.0);
        self.wide_widths(&f.list(inner.get("W")).unwrap_or_default(), f);
        if let Some(Obj::Ref(id)) = inner.get("CIDToGIDMap") {
            self.turned = f.stream(*id).map(|s| s.1);
        }
        match embedded(f, &about) {
            Some(s) => self.shape = s,
            None => {
                let name = f.real(d.get("BaseFont")).and_then(|o| o.name().map(String::from)).unwrap_or_default();
                self.shape = Shape::Like(library.find(&name, Face::look(f, &about)).into_iter().collect());
                self.turned = None;
                self.say(f, d);
                // Nothing said about them, or only that they are what they are.
                if codes.are == Are::Unknown && self.said.iter().all(|(c, l)| *c == *l as u32) {
                    let from = f.dict(inner.get("CIDSystemInfo")).and_then(|i| f.real(i.get("Ordering")));
                    let signs = matches!(&from, Some(Obj::Text(t)) if [&b"Japan"[..], b"GB", b"CNS", b"Korea", b"KR"].iter().any(|k| t.starts_with(k)));
                    let letters = f.real(d.get("ToUnicode")).is_some_and(|o| o.name().is_some());
                    let own = library.very(&name).filter(|_| !letters && !signs);
                    // Those that came with Windows Vista have an order of their own.
                    let odd = ["Calibri", "Cambria", "Candara", "Consolas", "Constantia", "Corbel"].iter().any(|n| name.contains(n));
                    codes.are = match () {
                        _ if letters => Are::Letters,
                        _ if signs => Are::Signs,
                        _ if odd => Are::Unknown,
                        _ => Are::Glyphs,
                    };
                    if let Some(own) = own {
                        self.very = true;
                        self.shape = Shape::Like(vec![own]);
                    }
                    self.said.clear();
                }
            }
        }
        self.codes = Some(codes);
    }

    /// What the document says that the codes stand for.
    fn say(&mut self, f: &File, d: &Dict) {
        if let Some(Obj::Ref(id)) = d.get("ToUnicode")
            && let Some((_, map)) = f.stream(*id)
        {
            self.said = said(&map);
        }
    }

    /// "[3 [500 600] 10 20 700]"
    fn wide_widths(&mut self, w: &[Obj], f: &File) {
        let mut i = 0;
        while let Some(from) = w.get(i).and_then(|o| f.number(Some(o))) {
            let from = from as u32;
            match f.real(w.get(i + 1)) {
                Some(Obj::List(v)) => {
                    for (k, w) in v.iter().enumerate().take(65536) {
                        self.widths.insert(from.saturating_add(k as u32), f.number(Some(w)).unwrap_or(1000.0) / 1000.0);
                    }
                    i += 2;
                }
                Some(Obj::Number(to)) => {
                    let much = f.number(w.get(i + 2)).unwrap_or(1000.0) / 1000.0;
                    (from..=to as u32).take(65536).for_each(|c| {
                        self.widths.insert(c, much);
                    });
                    i += 3;
                }
                _ => return,
            }
            if self.widths.len() > 100_000 {
                return;
            }
        }
    }

    /// The letters of a text, one after another.
    pub fn letters(&mut self, text: &[u8], library: &Library, to: &mut Vec<Letter>) {
        to.clear();
        let mut i = 0;
        while i < text.len() {
            let (code, n) = self.codes.as_ref().map_or((text[i] as u32, 1), |c| c.next(&text[i..]));
            i += n.max(1);
            let (glyph, width) = if let Some(c) = &self.codes {
                let number = c.number(code);
                let glyph = match &mut self.shape {
                    Shape::True(_) => (0, self.turned.as_ref().map_or(number as u16, |t| turned(t, number))),
                    Shape::Like(fonts) if self.very => (0, fonts.first().map_or(NONE, |_| number as u16)),
                    Shape::Post(o) => (0, self.turned.as_ref().map_or_else(|| o.numbered(number as u16), |t| turned(t, number))),
                    Shape::Like(fonts) => {
                        let l = self.said.get(&code).copied().or_else(|| c.are.letter(if c.are == Are::Letters { code } else { number }));
                        l.filter(|l| *l >= ' ').and_then(|l| like(fonts, l, library)).unwrap_or((0, NONE))
                    }
                    Shape::Drawn => (0, NONE),
                };
                (glyph, self.widths.get(&number).copied().or(self.width))
            } else {
                (self.glyphs.get(code as usize).copied().unwrap_or((0, NONE)), self.widths.get(&code).copied().or(self.width))
            };
            let own = match &self.shape {
                Shape::Like(v) if glyph.1 != NONE => v.get(glyph.0 as usize).map(|f| f.advance(glyph.1) / f.units),
                // Nothing says how wide they are but the font.
                Shape::Post(o) if width.is_none() && glyph.1 != NONE => Some(o.advance(glyph.1)),
                Shape::True(t) if width.is_none() => Some(t.advance(glyph.1) / t.units),
                Shape::Like(_) if width.is_none() => Some(0.25),
                _ => None,
            };
            // Another font than was meant is made to fit.
            let stretch = match (own, width) {
                (Some(o), Some(w)) if o > 0.0 && w > 0.0 => (w / o).clamp(0.5, 1.1),
                _ => 1.0,
            };
            to.push(Letter { code, glyph: (glyph.1 != NONE).then_some(glyph), width: width.or(own).unwrap_or(0.0), blank: n == 1 && code == 32, stretch });
        }
    }

    /// The page that draws a letter.
    pub fn page(&self, code: u32) -> Option<u32> {
        self.drawn.as_ref()?.pages.get(&code).copied()
    }

    /// How a glyph looks, and what makes it a size of 1.
    pub fn path(&self, g: (u8, u16)) -> (Rc<Path>, Matrix) {
        let m = match &self.shape {
            Shape::True(f) => Matrix::scale(1.0 / f.units, 1.0 / f.units),
            Shape::Post(o) => Matrix(o.scale),
            Shape::Like(v) => v.get(g.0 as usize).map_or(Matrix::IDENTITY, |f| Matrix::scale(1.0 / f.units, 1.0 / f.units)),
            Shape::Drawn => Matrix::IDENTITY,
        };
        let mut paths = self.paths.borrow_mut();
        if paths.len() > 600 {
            paths.clear();
        }
        let p = paths.entry(g).or_insert_with(|| {
            Rc::new(match &self.shape {
                Shape::True(f) => f.outline(g.1),
                Shape::Post(o) => o.outline(g.1),
                Shape::Like(v) => v.get(g.0 as usize).map(|f| f.outline(g.1)).unwrap_or_default(),
                Shape::Drawn => Path::default(),
            })
        });
        (p.clone(), m)
    }

    /// How much is kept for it.
    pub fn bytes(&self) -> usize {
        let own = match &self.shape {
            Shape::True(f) => f.bytes(),
            Shape::Post(o) => o.bytes(),
            _ => 0,
        };
        let codes = self.codes.as_ref().map_or(0, |c| (c.long.len() + c.ranges.len()) * 16);
        own + codes + self.turned.as_ref().map_or(0, Vec::len) + (self.widths.len() + self.said.len()) * 12 + 4096
    }
}

fn turned(map: &[u8], number: u32) -> u16 {
    let i = number as usize * 2;
    map.get(i..i + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

/// A font that has a letter, and its glyph.
fn like(fonts: &mut Vec<Rc<Font>>, l: char, library: &Library) -> Option<(u8, u16)> {
    let l = match l {
        '\u{2126}' => 'Ω',
        '\u{2206}' => 'Δ',
        '\u{2010}' | '\u{2011}' | '\u{ad}' => '-',
        '\u{a0}' => ' ',
        l => l,
    };
    if let Some(i) = fonts.iter().position(|f| f.glyph(l) != 0) {
        return Some((i as u8, fonts[i].glyph(l)));
    }
    if fonts.len() > 20 {
        return None;
    }
    let f = library.having(l)?;
    let g = f.glyph(l);
    fonts.push(f);
    Some((fonts.len() as u8 - 1, g))
}

/// Which letters the codes stand for.
fn said(b: &[u8]) -> HashMap<u32, char> {
    let code = |b: &[u8]| b.iter().take(4).fold(0u32, |n, c| n << 8 | *c as u32);
    let first = |b: &[u8]| char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).next()?.ok();
    let (mut out, mut had, mut r, mut left) = (HashMap::new(), Vec::new(), Reader::new(b), MOST);
    while let Some(o) = r.next(false, 0) {
        let Obj::Word(w) = &o else {
            if had.len() < MOST {
                had.push(o);
            }
            continue;
        };
        if w == "endbfchar" {
            out.extend(had.chunks_exact(2).filter_map(|p| if let [Obj::Text(a), Obj::Text(b)] = p { Some((code(a), first(b)?)) } else { None }));
        } else if w == "endbfrange" {
            for p in had.chunks_exact(3) {
                let [Obj::Text(a), Obj::Text(b), to] = p else { continue };
                for (i, c) in (code(a)..=code(b)).take(left.min(65536)).enumerate() {
                    left -= 1;
                    let l = match to {
                        Obj::Text(t) => first(t).and_then(|l| char::from_u32(l as u32 + i as u32)),
                        Obj::List(v) => v.get(i).and_then(|t| if let Obj::Text(t) = t { first(t) } else { None }),
                        _ => None,
                    };
                    out.extend(l.map(|l| (c, l)));
                }
            }
        }
        had.clear();
        if out.len() > 100_000 {
            break;
        }
    }
    out
}
