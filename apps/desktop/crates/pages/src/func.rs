//! Functions: how a document says that one number follows from another.

use engine::files::pdf::{File, Obj, Reader};

pub enum Func {
    Same,
    /// Numbers in a grid, and between them what lies between.
    Table {
        domain: Vec<f32>,
        range: Vec<f32>,
        size: Vec<usize>,
        encode: Vec<f32>,
        decode: Vec<f32>,
        all: Vec<f32>,
    },
    Power {
        domain: Vec<f32>,
        from: Vec<f32>,
        to: Vec<f32>,
        n: f32,
    },
    Parts {
        domain: Vec<f32>,
        parts: Vec<Func>,
        bounds: Vec<f32>,
        encode: Vec<f32>,
    },
    Program {
        domain: Vec<f32>,
        range: Vec<f32>,
        all: Vec<Op>,
    },
    /// One for each number that comes out.
    Each(Vec<Func>),
}

pub enum Op {
    Push(f32),
    Do(Word),
    If(Vec<Op>),
    Either(Vec<Op>, Vec<Op>),
}

macro_rules! words {
    ($($name:ident $say:literal)*) => {
        #[derive(Clone, Copy)]
        pub enum Word { $($name),* }
        impl Word {
            fn of(w: &str) -> Option<Word> {
                match w { $($say => Some(Word::$name),)* _ => None }
            }
        }
    };
}
words! {
    Abs "abs" Add "add" Sub "sub" Mul "mul" Div "div" Idiv "idiv" Mod "mod" Neg "neg" Sin "sin" Cos "cos" Atan "atan" Exp "exp" Ln "ln" Log "log" Sqrt "sqrt"
    Ceiling "ceiling" Floor "floor" Round "round" Truncate "truncate" Cvi "cvi" Cvr "cvr" Eq "eq" Ne "ne" Gt "gt" Ge "ge" Lt "lt" Le "le" And "and" Or "or" Xor "xor"
    Not "not" Shift "bitshift" True "true" False "false" Pop "pop" Exch "exch" Dup "dup" Copy "copy" Index "index" Roll "roll"
}

fn mix(x: f32, a: f32, b: f32, to: (f32, f32)) -> f32 {
    if b == a { to.0 } else { to.0 + (x - a) * (to.1 - to.0) / (b - a) }
}

fn held(x: f32, r: &[f32], i: usize) -> f32 {
    match r.get(i * 2..i * 2 + 2) {
        Some(&[a, b]) if a <= b => x.clamp(a, b),
        _ => x,
    }
}

/// What all parts of a function may take: numbers in tables, and steps. Each
/// part counts as `PART` of them.
const MOST: usize = 1 << 22;
const PART: usize = 1 << 10;
/// The most steps of one program.
const STEPS: usize = 1 << 13;

impl Func {
    pub fn read(f: &File, o: Option<&Obj>) -> Option<Func> {
        Func::part(f, o, 0, &mut MOST.clone())
    }

    fn part(f: &File, o: Option<&Obj>, deep: usize, left: &mut usize) -> Option<Func> {
        if deep > 6 {
            return None;
        }
        *left = left.checked_sub(PART)?;
        let (d, id) = match (f.real(o)?, o) {
            (Obj::List(v), _) => return Some(Func::Each(v.iter().take(32).map(|o| Func::part(f, Some(o), deep + 1, left)).collect::<Option<_>>()?)),
            (Obj::Dict(d), Some(Obj::Ref(id))) => (d, *id),
            (Obj::Dict(d), _) => (d, 0),
            _ => return Some(Func::Same),
        };
        let list = |k: &str| f.numbers(d.get(k)).unwrap_or_default();
        let (domain, range) = (list("Domain"), list("Range"));
        Some(match f.number(d.get("FunctionType"))? as i32 {
            0 => {
                let size: Vec<usize> = list("Size").iter().map(|n| (*n as usize).max(1)).collect();
                let (bits, out) = (f.number(d.get("BitsPerSample"))? as usize, range.len() / 2);
                let count = size.iter().try_fold(out, |a, b| a.checked_mul(*b)).filter(|n| *n > 0)?;
                *left = left.checked_sub(count)?;
                if size.len() != domain.len() / 2 || size.is_empty() || size.len() > 8 || !(1..=32).contains(&bits) {
                    return None;
                }
                let data = f.stream(id)?.1;
                *left = left.checked_sub(data.len() / 8)?;
                let most = ((1u64 << bits) - 1) as f32;
                let (mut hold, mut n, mut i) = (0u64, 0, 0);
                let all = (0..count).map(|_| {
                    while n < bits {
                        hold = hold << 8 | data.get(i).copied().unwrap_or(0) as u64;
                        (n, i) = (n + 8, i + 1);
                    }
                    n -= bits;
                    (hold >> n & ((1 << bits) - 1)) as f32 / most
                });
                let all = all.collect();
                let encode = Some(list("Encode")).filter(|e| e.len() >= size.len() * 2).unwrap_or_else(|| size.iter().flat_map(|s| [0.0, *s as f32 - 1.0]).collect());
                let decode = Some(list("Decode")).filter(|e| e.len() >= out * 2).unwrap_or_else(|| range.clone());
                Func::Table { domain, range, size, encode, decode, all }
            }
            2 => {
                let from = Some(list("C0")).filter(|c| !c.is_empty()).unwrap_or(vec![0.0]);
                let to = Some(list("C1")).filter(|c| !c.is_empty()).unwrap_or(vec![1.0]);
                Func::Power { domain, from, to, n: f.number(d.get("N"))? }
            }
            3 => {
                let parts: Vec<Func> = f.list(d.get("Functions"))?.iter().take(256).map(|o| Func::part(f, Some(o), deep + 1, left)).collect::<Option<_>>()?;
                let (bounds, encode) = (list("Bounds"), list("Encode"));
                if parts.is_empty() || bounds.len() + 1 < parts.len() || encode.len() < parts.len() * 2 || domain.len() < 2 {
                    return None;
                }
                Func::Parts { domain, parts, bounds, encode }
            }
            4 => {
                let data = f.stream(id)?.1;
                *left = left.checked_sub(data.len() / 8)?;
                let mut r = Reader::new(&data);
                while !matches!(r.next(false, 0)?, Obj::Word(w) if w == "{") {}
                Func::Program { domain, range, all: program(&mut r, 0, &mut STEPS.clone())? }
            }
            _ => return None,
        })
    }

    /// What comes out for `x`.
    pub fn eval(&self, x: &[f32], out: &mut Vec<f32>) {
        out.clear();
        self.add(x, out);
    }

    fn add(&self, x: &[f32], out: &mut Vec<f32>) {
        let x0 = x.first().copied().unwrap_or(0.0);
        match self {
            Func::Same => out.extend(x),
            Func::Each(v) => v.iter().for_each(|f| f.add(x, out)),
            Func::Power { domain, from, to, n } => {
                let x = held(x0, domain, 0);
                let k = if *n == 1.0 { x } else { x.powf(*n) };
                out.extend(from.iter().zip(to).map(|(a, b)| a + k * (b - a)));
            }
            Func::Parts { domain, parts, bounds, encode } => {
                let x = held(x0, domain, 0);
                let i = bounds.iter().take(parts.len() - 1).position(|b| x < *b).unwrap_or(parts.len() - 1);
                let a = if i == 0 { domain[0] } else { bounds[i - 1] };
                let b = if i + 1 == parts.len() { domain[1] } else { bounds[i] };
                parts[i].add(&[mix(x, a, b, (encode[i * 2], encode[i * 2 + 1]))], out);
            }
            Func::Table { domain, range, size, encode, decode, all } => {
                let n = range.len() / 2;
                let mut at = [(0usize, 0f32); 8];
                for (i, s) in size.iter().enumerate() {
                    let v = held(x.get(i).copied().unwrap_or(0.0), domain, i);
                    let e = mix(v, domain[i * 2], domain[i * 2 + 1], (encode[i * 2], encode[i * 2 + 1])).clamp(0.0, *s as f32 - 1.0);
                    let lo = (e as usize).min(s.saturating_sub(2));
                    at[i] = (lo, e - lo as f32);
                }
                let begin = out.len();
                out.resize(begin + n, 0.0);
                for c in 0..1usize << size.len() {
                    let (mut k, mut place, mut step) = (1.0, 0, 1);
                    for (i, s) in size.iter().enumerate() {
                        let up = c >> i & 1;
                        k *= if up == 1 { at[i].1 } else { 1.0 - at[i].1 };
                        place += (at[i].0 + up).min(s - 1) * step;
                        step *= s;
                    }
                    if k > 0.0 {
                        out[begin..].iter_mut().zip(&all[place * n..]).for_each(|(o, v)| *o += v * k);
                    }
                }
                for (i, o) in out[begin..].iter_mut().enumerate() {
                    *o = held(mix(*o, 0.0, 1.0, (decode[i * 2], decode[i * 2 + 1])), range, i);
                }
            }
            Func::Program { domain, range, all } => {
                let mut s: Vec<f32> = x.iter().enumerate().map(|(i, x)| held(*x, domain, i)).collect();
                let _ = follow(all, &mut s);
                let n = range.len() / 2;
                let from = s.len().saturating_sub(n);
                out.extend((0..n).map(|i| held(s.get(from + i).copied().unwrap_or(0.0), range, i)));
            }
        }
    }
}

fn program(r: &mut Reader, deep: usize, left: &mut usize) -> Option<Vec<Op>> {
    let (mut v, mut had): (Vec<Op>, Vec<Vec<Op>>) = (Vec::new(), Vec::new());
    loop {
        *left = left.checked_sub(1)?;
        match r.next(false, 0)? {
            Obj::Number(n) => v.push(Op::Push(n as f32)),
            Obj::Word(w) => match w.as_str() {
                "{" if deep < 20 => had.push(program(r, deep + 1, left)?),
                "}" => return Some(v),
                "if" => v.push(Op::If(had.pop()?)),
                "ifelse" => {
                    let no = had.pop()?;
                    v.push(Op::Either(had.pop()?, no));
                }
                w => v.push(Op::Do(Word::of(w)?)),
            },
            _ => return None,
        }
    }
}

fn follow(all: &[Op], s: &mut Vec<f32>) -> Option<()> {
    let yes = |b: bool| b as u8 as f32;
    for op in all {
        if s.len() > 200 {
            return None;
        }
        let w = match op {
            Op::Push(n) => {
                s.push(*n);
                continue;
            }
            Op::If(v) => {
                if s.pop()? != 0.0 {
                    follow(v, s)?;
                }
                continue;
            }
            Op::Either(a, b) => {
                let which = if s.pop()? != 0.0 { a } else { b };
                follow(which, s)?;
                continue;
            }
            Op::Do(w) => *w,
        };
        use Word::*;
        let v = match w {
            True => 1.0,
            False => 0.0,
            Pop => {
                s.pop()?;
                continue;
            }
            Dup => *s.last()?,
            Exch => {
                let n = s.len().checked_sub(2)?;
                s.swap(n, n + 1);
                continue;
            }
            Copy => {
                let n = s.pop()?.max(0.0) as usize;
                let from = s.len().checked_sub(n)?;
                s.extend_from_within(from..);
                continue;
            }
            Index => {
                let n = s.pop()?.max(0.0) as usize;
                *s.get(s.len().checked_sub(n + 1)?)?
            }
            Roll => {
                let (j, n) = (s.pop()? as i64, s.pop()?.max(0.0) as usize);
                let from = s.len().checked_sub(n)?;
                if n > 0 {
                    s[from..].rotate_right(j.rem_euclid(n as i64) as usize);
                }
                continue;
            }
            Abs | Neg | Sin | Cos | Ln | Log | Sqrt | Ceiling | Floor | Round | Truncate | Cvi | Cvr | Not => {
                let a = s.pop()?;
                match w {
                    Abs => a.abs(),
                    Neg => -a,
                    Sin => a.to_radians().sin(),
                    Cos => a.to_radians().cos(),
                    Ln => a.ln(),
                    Log => a.log10(),
                    Sqrt => a.max(0.0).sqrt(),
                    Ceiling => a.ceil(),
                    Floor => a.floor(),
                    Round => (a + 0.5).floor(),
                    Truncate | Cvi => a.trunc(),
                    // Of what is true or false mostly.
                    Not if a == 0.0 || a == 1.0 => 1.0 - a,
                    Not => !(a as i32) as f32,
                    _ => a,
                }
            }
            _ => {
                let (b, a) = (s.pop()?, s.pop()?);
                match w {
                    Add => a + b,
                    Sub => a - b,
                    Mul => a * b,
                    Div => a / b,
                    Idiv => (a as i32).checked_div(b as i32)? as f32,
                    Mod => (a as i32).checked_rem(b as i32)? as f32,
                    Atan => a.atan2(b).to_degrees().rem_euclid(360.0),
                    Exp => a.powf(b),
                    Eq => yes(a == b),
                    Ne => yes(a != b),
                    Gt => yes(a > b),
                    Ge => yes(a >= b),
                    Lt => yes(a < b),
                    Le => yes(a <= b),
                    And => (a as i32 & b as i32) as f32,
                    Or => (a as i32 | b as i32) as f32,
                    Xor => (a as i32 ^ b as i32) as f32,
                    _ => {
                        let n = (b as i32).clamp(-31, 31);
                        (if n >= 0 { (a as i32) << n } else { a as i32 >> -n }) as f32
                    }
                }
            }
        };
        s.push(if v.is_finite() { v } else { 0.0 });
    }
    Some(())
}
