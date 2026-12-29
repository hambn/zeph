//! Reading an expression, in the many ways people type one.

use super::{F, FUNCTIONS, b};
use super::X::{self, *};

#[derive(Clone, Copy, PartialEq, Debug)]
enum T {
    Num(f64),
    Const(char),
    Var(char),
    Call(F),
    Op(char),
    Of,
    Off,
    On,
}

const WORDS: &[(&str, &str)] = &[
    ("square root of", "sqrt"), ("cube root of", "cbrt"), ("divided by", "/"), ("multiplied by", "*"), ("to the power of", "^"),
    ("squared", "^2"), ("cubed", "^3"), ("times", "*"), ("plus", "+"), ("minus", "-"), ("over", "/"), ("percent", "%"), ("degrees", "°"), ("degree", "°"), ("deg", "°"),
];

struct Reader {
    t: Vec<T>,
    i: usize,
    /// Inside |…|, where the next bar closes.
    bars: usize,
    deep: usize,
}

impl Reader {
    fn peek(&self) -> Option<T> {
        self.t.get(self.i).copied()
    }

    fn eat(&mut self, op: char) -> bool {
        let yes = self.peek() == Some(T::Op(op));
        self.i += yes as usize;
        yes
    }

    fn any(&mut self) -> Option<X> {
        self.deep += 1;
        if self.deep > 60 {
            return None;
        }
        let mut l = self.sum()?;
        loop {
            let f = match self.peek() {
                Some(T::Op('&')) => F::And,
                Some(T::Op('|')) if self.bars == 0 => F::Or,
                Some(T::Op('⊻')) => F::Xor,
                Some(T::Op('«')) => F::Shl,
                Some(T::Op('»')) => F::Shr,
                _ => break,
            };
            self.i += 1;
            l = Call(f, vec![l, self.sum()?]);
        }
        self.deep -= 1;
        Some(l)
    }

    fn sum(&mut self) -> Option<X> {
        let mut l = self.product()?;
        loop {
            let plus = self.eat('+');
            if !plus && !self.eat('-') {
                return Some(l);
            }
            let r = self.product()?;
            l = match (r, plus) {
                // 80 + 15% is what a shop means by it.
                (Percent(p), _) => {
                    let k = Div(p, b(Num(100.0)));
                    let k = if plus { Add(b(Num(1.0)), b(k)) } else { Sub(b(Num(1.0)), b(k)) };
                    Mul(b(l), b(k))
                }
                (r, true) => Add(b(l), b(r)),
                (r, false) => Sub(b(l), b(r)),
            };
        }
    }

    fn starts_atom(&self) -> bool {
        match self.peek() {
            Some(T::Num(_) | T::Const(_) | T::Var(_) | T::Call(_)) => true,
            Some(T::Op('(')) => true,
            Some(T::Op('|')) => self.bars == 0 && self.t[self.i + 1..].contains(&T::Op('|')),
            _ => false,
        }
    }

    fn product(&mut self) -> Option<X> {
        let mut l = self.signed()?;
        loop {
            l = match self.peek() {
                Some(T::Op('*')) => {
                    self.i += 1;
                    Mul(b(l), b(self.signed()?))
                }
                Some(T::Op('/')) => {
                    self.i += 1;
                    Div(b(l), b(self.signed()?))
                }
                Some(T::Call(F::Mod)) if self.t.get(self.i + 1) != Some(&T::Op('(')) || matches!(self.t.get(self.i.wrapping_sub(1)), Some(T::Num(_) | T::Op(')'))) => {
                    self.i += 1;
                    Call(F::Mod, vec![l, self.signed()?])
                }
                Some(T::Call(f @ (F::Choose | F::Perm))) if matches!(l, Num(_)) => {
                    self.i += 1;
                    Call(f, vec![l, self.signed()?])
                }
                Some(T::Op('%')) => {
                    // A number after it makes it a remainder.
                    self.i += 1;
                    Call(F::Mod, vec![l, self.signed()?])
                }
                Some(T::Of) => {
                    self.i += 1;
                    Mul(b(l), b(self.signed()?))
                }
                Some(t @ (T::Off | T::On)) => {
                    self.i += 1;
                    let k = if t == T::Off { Sub(b(Num(1.0)), b(l)) } else { Add(b(Num(1.0)), b(l)) };
                    Mul(b(self.signed()?), b(k))
                }
                _ if self.starts_atom() && !(matches!(self.peek(), Some(T::Num(_))) && matches!(l, Num(_))) => Mul(b(l), b(self.power()?)),
                _ => return Some(l),
            };
        }
    }

    fn signed(&mut self) -> Option<X> {
        if self.eat('-') {
            return Some(Neg(b(self.signed()?)));
        }
        if self.eat('+') {
            return self.signed();
        }
        self.power()
    }

    fn power(&mut self) -> Option<X> {
        let l = self.postfix()?;
        if self.eat('^') {
            self.deep += 1;
            if self.deep > 60 {
                return None;
            }
            let r = self.signed()?;
            self.deep -= 1;
            return Some(Pow(b(l), b(r)));
        }
        Some(l)
    }

    fn postfix(&mut self) -> Option<X> {
        let mut l = self.atom()?;
        loop {
            if self.eat('!') {
                l = Call(F::Fact, vec![l]);
            } else if self.eat('°') {
                l = Mul(b(l), b(Div(b(Const('π')), b(Num(180.0)))));
            } else if self.peek() == Some(T::Op('%')) {
                self.i += 1;
                if self.starts_atom() {
                    self.i -= 1;
                    return Some(l);
                }
                l = Percent(b(l));
            } else {
                return Some(l);
            }
        }
    }

    fn atom(&mut self) -> Option<X> {
        let t = self.peek()?;
        self.i += 1;
        match t {
            T::Num(n) => Some(Num(n)),
            T::Const(c) => Some(Const(c)),
            T::Var(c) => Some(Var(c)),
            T::Op('(') => {
                let bars = std::mem::take(&mut self.bars);
                let x = self.any()?;
                self.bars = bars;
                // Someone still typing has not closed it yet.
                (self.eat(')') || self.peek().is_none()).then_some(x)
            }
            T::Op('|') => {
                self.bars += 1;
                let x = self.any()?;
                self.bars -= 1;
                self.eat('|').then(|| Call(F::Abs, vec![x]))
            }
            T::Call(f) => self.call(f),
            _ => None,
        }
    }

    fn call(&mut self, f: F) -> Option<X> {
        // sin²(x), sin^-1(x)
        let mut raise = None;
        let mut f = f;
        if self.peek() == Some(T::Op('^')) {
            self.i += 1;
            let neg = self.eat('-');
            let Some(T::Num(n)) = self.peek() else { return None };
            self.i += 1;
            match (neg, n, f) {
                (true, 1.0, F::Sin) => f = F::Asin,
                (true, 1.0, F::Cos) => f = F::Acos,
                (true, 1.0, F::Tan) => f = F::Atan,
                _ => raise = Some(if neg { -n } else { n }),
            }
        }
        let args = if self.eat('(') {
            let bars = std::mem::take(&mut self.bars);
            let mut v = vec![self.any()?];
            while self.eat(',') {
                v.push(self.any()?);
            }
            self.bars = bars;
            if !self.eat(')') && self.peek().is_some() {
                return None;
            }
            v
        } else {
            // sin 2x takes the 2x, sin x cos x stops at the cosine.
            let mut x = if self.eat('-') { Neg(b(self.power()?)) } else { self.power()? };
            while matches!(self.peek(), Some(T::Var(_) | T::Const(_))) {
                x = Mul(b(x), b(self.power()?));
            }
            vec![x]
        };
        let (least, most) = f.takes();
        if args.len() < least || args.len() > most {
            return None;
        }
        let x = Call(f, args);
        Some(match raise {
            Some(n) => Pow(b(x), b(Num(n))),
            None => x,
        })
    }
}

/// Whether an equation has names in it, as "tcp-port=80", that only make sense
/// as maths letter by letter.
pub fn is_named(text: &str) -> bool {
    let letters = |w: &str| tokens(w).map_or(0, |t| t.iter().filter(|t| matches!(t, T::Var(_) | T::Const('e'))).count());
    let (left, _) = text.split_once('=').unwrap_or((text, ""));
    letters(left.trim()) == 3 && left.trim().chars().all(char::is_alphabetic) && left.contains(|c: char| !"abcxyz ".contains(c)) || text.split(|c: char| !c.is_alphabetic()).any(|w| letters(w) > 3)
}

fn tokens(text: &str) -> Option<Vec<T>> {
    let mut s = format!(" {} ", text.to_lowercase());
    for (from, to) in WORDS {
        if s.contains(from) {
            s = s.replace(&format!(" {from} "), &format!(" {to} "));
        }
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut depth: Vec<bool> = Vec::new();
    let mut i = 0;
    let starts = |i: usize, w: &str| w.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x));
    while i < c.len() {
        let x = c[i];
        if x.is_whitespace() {
            i += 1;
            continue;
        }
        if x.is_ascii_digit() || (x == '.' && c.get(i + 1).is_some_and(char::is_ascii_digit)) {
            let radix = match c.get(i + 1) {
                Some('x') if x == '0' => 16,
                Some('b') if x == '0' => 2,
                Some('o') if x == '0' => 8,
                _ => 0,
            };
            if radix > 0 && c.get(i + 2).is_some_and(|d| d.is_digit(radix)) {
                i += 2;
                let mut v = 0.0;
                while let Some(d) = c.get(i).and_then(|d| d.to_digit(radix)) {
                    v = v * radix as f64 + d as f64;
                    i += 1;
                }
                out.push(T::Num(v));
                continue;
            }
            let mut n = String::new();
            // Inside a call a comma parts arguments, elsewhere thousands.
            let commas = !depth.last().copied().unwrap_or(false);
            while let Some(&d) = c.get(i) {
                let three = |i: usize| (1..4).all(|k| c.get(i + k).is_some_and(char::is_ascii_digit)) && !c.get(i + 4).is_some_and(char::is_ascii_digit);
                if d.is_ascii_digit() || (d == '.' && !n.contains('.')) {
                    n.push(d);
                } else if d == '_' || (d == ',' && commas && three(i)) {
                } else if d == 'e' && c.get(i + 1).is_some_and(|k| k.is_ascii_digit() || (matches!(k, '-' | '+') && c.get(i + 2).is_some_and(char::is_ascii_digit))) && !n.contains('e') {
                    n.push('e');
                    n.push(c[i + 1]);
                    i += 1;
                } else {
                    break;
                }
                i += 1;
            }
            out.push(T::Num(n.parse().ok()?));
            continue;
        }
        if let Some(d) = "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|k| k == x) {
            out.extend([T::Op('^'), T::Num(d as f64)]);
            i += 1;
            continue;
        }
        if x.is_alphabetic() || x == '√' || x == '∛' {
            let end = |n: usize| !c.get(i + n).is_some_and(|k| k.is_alphabetic());
            let begins = i == 0 || !c[i - 1].is_alphabetic();
            let word = [("of", T::Of), ("off", T::Off), ("on", T::On), ("and", T::Op('&')), ("or", T::Op('|')), ("xor", T::Op('⊻'))];
            if let Some((w, t)) = word.iter().find(|w| begins && starts(i, w.0) && end(w.0.len())) {
                out.push(*t);
                i += w.len();
                continue;
            }
            if let Some((w, f)) = FUNCTIONS.iter().find(|f| starts(i, f.0)) {
                out.push(T::Call(*f));
                i += w.chars().count();
                continue;
            }
            for (w, k) in [("pi", 'π'), ("π", 'π'), ("tau", 'τ'), ("τ", 'τ'), ("phi", 'φ'), ("φ", 'φ'), ("theta", 'θ'), ("e", 'e')] {
                if starts(i, w) {
                    out.push(if k == 'θ' { T::Var(k) } else { T::Const(k) });
                    i += w.chars().count();
                    break;
                }
                if k == 'e' {
                    out.push(T::Var(x));
                    i += 1;
                }
            }
            continue;
        }
        let two = c.get(i + 1).copied().unwrap_or(' ');
        let (op, n) = match (x, two) {
            ('*', '*') => ('^', 2),
            ('<', '<') => ('«', 2),
            ('>', '>') => ('»', 2),
            ('×' | '·' | '∙' | '⋅', _) => ('*', 1),
            ('÷' | '∕', _) => ('/', 1),
            ('−' | '–', _) => ('-', 1),
            ('[' | '{', _) => ('(', 1),
            (']' | '}', _) => (')', 1),
            ('+' | '-' | '*' | '/' | '^' | '(' | ')' | '!' | '%' | ',' | '|' | '&' | '°' | '~' | ';', _) => (x, 1),
            _ => return None,
        };
        if op == '(' {
            depth.push(matches!(out.last(), Some(T::Call(_))));
        } else if op == ')' {
            depth.pop();
        }
        out.push(T::Op(if op == ';' { ',' } else { op }));
        i += n;
    }
    Some(out)
}

/// Read a whole expression.
pub fn read(text: &str) -> Option<X> {
    if text.len() > 2000 {
        return None;
    }
    let mut r = Reader { t: tokens(text)?, i: 0, bars: 0, deep: 0 };
    if r.t.is_empty() {
        return None;
    }
    let x = r.any()?;
    (r.i == r.t.len()).then_some(x)
}
