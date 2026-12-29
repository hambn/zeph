//! Writing an expression the way people do.

use super::{F, b};
use super::X::{self, *};
use super::number::{fraction, number, raised};

impl X {
    pub fn write(&self) -> String {
        self.at_level(0)
    }

    /// Level: 0 sums, 1 products, 2 powers, 3 something that needs no brackets.
    fn at_level(&self, need: u8) -> String {
        let (level, s) = match self {
            Num(n) if *n < 0.0 => (0, format!("−{}", number(-n))),
            Num(n) => match fraction(*n).filter(|f| f.1 > 1.0 && number(*n).len() > 6) {
                Some((p, q)) => (1, format!("{}/{}", number(p), number(q))),
                None => (3, number(*n)),
            },
            Const(c) | Var(c) => (3, c.to_string()),
            Neg(a) => (0, format!("−{}", a.at_level(1))),
            Add(p, q) => (0, format!("{} + {}", p.at_level(0), q.at_level(0))),
            Sub(p, q) => (0, format!("{} − {}", p.at_level(0), q.at_level(1))),
            Mul(p, q) => {
                // A fraction in front goes under the line: x³/3, not 1/3x³.
                if let Num(n) = **p {
                    if let Some((t, u)) = fraction(n).filter(|f| f.1 > 1.0 && number(n).len() > 4 || n == 0.5) {
                        let top = if t.abs() == 1.0 { q.at_level(1) } else { format!("{}{}", number(t.abs()), q.at_level(2)) };
                        return wrap(need > 1 || (need > 0 && n < 0.0), format!("{}{top}/{}", if t < 0.0 { "−" } else { "" }, number(u)));
                    }
                }
                let (l, r) = (p.at_level(1), q.at_level(if let Mul(..) = **q { 1 } else { 2 }));
                let tight = l.ends_with(|c: char| c.is_ascii_digit() || c == ')') && !r.starts_with(|c: char| c.is_ascii_digit()) || matches!((&**p, &**q), (Var(_) | Const(_), Var(_) | Pow(..)) if r.starts_with(char::is_alphabetic));
                (1, format!("{l}{}{r}", if tight { "" } else if r.starts_with(|c: char| c.is_ascii_digit()) || l.ends_with(|c: char| c.is_ascii_digit()) { " × " } else { " " }))
            }
            Div(p, q) => (1, format!("{}/{}", p.at_level(1), match &**q {
                Mul(..) => format!("({})", q.at_level(0)),
                _ => q.at_level(2),
            })),
            Pow(p, n) => {
                let base = p.at_level(3);
                (2, match **n {
                    Num(0.5) => format!("√{}", if base.chars().count() == 1 || base.starts_with('(') { base } else { format!("({})", p.at_level(0)) }),
                    Num(k) if k.fract() == 0.0 && k.abs() < 1000.0 => format!("{base}{}", raised(k as i64)),
                    _ => {
                        let t = n.at_level(0);
                        if t.chars().count() == 1 { format!("{base}^{t}") } else { format!("{base}^({t})") }
                    }
                })
            }
            Percent(a) => (3, format!("{}%", a.at_level(3))),
            Call(F::Fact, v) => (3, format!("{}!", v[0].at_level(3))),
            Call(f @ (F::And | F::Or | F::Xor | F::Shl | F::Shr | F::Mod), v) => {
                let o = match f {
                    F::And => "and",
                    F::Or => "or",
                    F::Xor => "xor",
                    F::Shl => "<<",
                    F::Shr => ">>",
                    _ => "mod",
                };
                (1, format!("{} {o} {}", v[0].at_level(2), v[1].at_level(2)))
            }
            Call(F::Abs, v) => (3, format!("|{}|", v[0].at_level(0))),
            Call(F::Sqrt, v) if matches!(v[0], Num(_) | Var(_) | Const(_)) => (3, format!("√{}", v[0].at_level(3))),
            Call(F::Exp, v) => return Pow(b(Const('e')), b(v[0].clone())).at_level(need),
            Call(f, v) => (3, format!("{}({})", f.name(), v.iter().map(|x| x.at_level(0)).collect::<Vec<_>>().join(", "))),
        };
        wrap(level < need, s)
    }
}

fn wrap(yes: bool, s: String) -> String {
    if yes { format!("({s})") } else { s }
}
