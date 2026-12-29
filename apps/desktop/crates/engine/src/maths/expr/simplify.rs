//! The same expression, written shorter: terms and factors that belong
//! together are gathered.

use super::{F, b, power};
use super::X::{self, *};
use super::number::fraction;

impl X {
    /// Numbers worked out, like terms and factors brought together.
    pub fn simple(&self) -> X {
        match self {
            Num(_) | Const(_) | Var(_) => self.clone(),
            Percent(a) => Div(a.clone(), b(Num(100.0))).simple(),
            Neg(_) | Add(..) | Sub(..) => {
                let mut terms: Vec<(f64, X, String)> = Vec::new();
                self.terms(1.0, &mut terms);
                terms.retain(|t| t.0.abs() > 1e-13);
                terms.sort_by(|p, q| q.1.degree().total_cmp(&p.1.degree()));
                let mut out: Option<X> = None;
                for (k, x, _) in terms {
                    let t = |k: f64| times(k, x.clone());
                    out = Some(match out {
                        None => t(k),
                        Some(o) if k < 0.0 => Sub(b(o), b(t(-k))),
                        Some(o) => Add(b(o), b(t(k))),
                    });
                }
                out.unwrap_or(Num(0.0))
            }
            Mul(..) | Div(..) | Pow(..) => {
                let mut k = 1.0;
                let mut fs: Vec<(X, f64, String)> = Vec::new();
                self.factors(1.0, &mut k, &mut fs);
                if k == 0.0 {
                    return Num(0.0);
                }
                fs.retain(|f| f.1 != 0.0);
                let weight = |x: &X| match x {
                    Num(_) | Const(_) => 0,
                    Var(_) => 1,
                    Call(..) => 3,
                    _ => 2,
                };
                fs.sort_by_key(|f| weight(&f.0));
                let join = |v: Vec<X>| v.into_iter().reduce(|p, q| Mul(b(p), b(q)));
                let raise = |x: X, n: f64| if n == 1.0 { x } else { Pow(b(x), b(Num(n))) };
                let top = join(fs.iter().filter(|f| f.1 > 0.0).map(|f| raise(f.0.clone(), f.1)).collect());
                let under = join(fs.iter().filter(|f| f.1 < 0.0).map(|f| raise(f.0.clone(), -f.1)).collect());
                match (top, under) {
                    (None, None) => Num(k),
                    (Some(t), None) => times(k, t),
                    (t, Some(u)) => {
                        let (p, q) = fraction(k.abs()).unwrap_or((k.abs(), 1.0));
                        let t = times(p, t.unwrap_or(Num(1.0)));
                        let d = Div(b(t), b(times(q, u)));
                        if k < 0.0 { Neg(b(d)) } else { d }
                    }
                }
            }
            Call(f, v) => {
                let v: Vec<X> = v.iter().map(X::simple).collect();
                if v.iter().all(|x| matches!(x, Num(_))) {
                    let r = f.of(&v.iter().map(|x| x.eval(&[])).collect::<Vec<_>>());
                    if r.is_finite() && fraction(r).is_some_and(|f| f.1 < 100.0) {
                        return Num(r);
                    }
                }
                match (f, &v[..]) {
                    (F::Ln, [Const('e')]) => Num(1.0),
                    (F::Exp, [Num(1.0)]) => Const('e'),
                    (F::Exp, [Call(F::Ln, u)]) | (F::Ln, [Call(F::Exp, u)]) => u[0].clone(),
                    (F::Ln, [Pow(p, n)]) if **p == Const('e') => *n.clone(),
                    _ => Call(*f, v),
                }
            }
        }
    }

    fn terms(&self, k: f64, out: &mut Vec<(f64, X, String)>) {
        match self {
            Neg(a) => a.terms(-k, out),
            Add(p, q) => {
                p.terms(k, out);
                q.terms(k, out);
            }
            Sub(p, q) => {
                p.terms(k, out);
                q.terms(-k, out);
            }
            x => {
                let s = x.simple();
                if let Neg(_) | Add(..) | Sub(..) = s {
                    return s.terms(k, out);
                }
                let (n, rest) = s.split();
                let key = rest.write();
                match out.iter_mut().find(|t| t.2 == key) {
                    Some(t) => t.0 += k * n,
                    None => out.push((k * n, rest, key)),
                }
            }
        }
    }

    /// Its number in front, and what that multiplies.
    fn split(&self) -> (f64, X) {
        match self {
            Num(n) => (*n, Num(1.0)),
            Mul(p, q) => match &**p {
                Num(n) => (*n, *q.clone()),
                Mul(..) => {
                    let (n, r) = p.split();
                    (n, Mul(b(r), q.clone()))
                }
                _ => (1.0, self.clone()),
            },
            Div(p, q) => {
                let (n, r) = p.split();
                let (m, s) = q.split();
                (n / m, if s == Num(1.0) { r } else { Div(b(r), b(s)) })
            }
            Neg(a) => {
                let (n, r) = a.split();
                (-n, r)
            }
            x => (1.0, x.clone()),
        }
    }

    fn factors(&self, n: f64, k: &mut f64, out: &mut Vec<(X, f64, String)>) {
        match self {
            Num(v) => *k *= power(*v, n),
            Neg(a) if n.fract() == 0.0 => {
                *k *= (-1f64).powf(n);
                a.factors(n, k, out);
            }
            Mul(p, q) if n.fract() == 0.0 => {
                p.factors(n, k, out);
                q.factors(n, k, out);
            }
            Div(p, q) if n.fract() == 0.0 => {
                p.factors(n, k, out);
                q.factors(-n, k, out);
            }
            Pow(p, m) if n.fract() == 0.0 && matches!(m.simple(), Num(_)) => {
                let Num(m) = m.simple() else { return };
                if let Num(v) = p.simple() {
                    let r = power(v, m * n);
                    // Keep 2^0.5 as it is.
                    if fraction(r).is_some() {
                        *k *= r;
                    } else {
                        push(out, Num(v), m * n);
                    }
                } else if m.fract() == 0.0 || matches!(**p, Var(_) | Const(_) | Call(..)) {
                    p.factors(m * n, k, out);
                } else {
                    push(out, p.simple(), m * n);
                }
            }
            Pow(p, m) => push(out, Pow(b(p.simple()), b(m.simple())), n),
            x @ (Add(..) | Sub(..) | Call(..) | Percent(_) | Neg(_) | Mul(..) | Div(..)) => match x.simple() {
                s @ (Num(_) | Mul(..) | Div(..) | Neg(_)) if s != *x && n.fract() == 0.0 => s.factors(n, k, out),
                s => push(out, s, n),
            },
            x => push(out, x.clone(), n),
        }
    }

    /// For ordering terms: the highest power in it.
    fn degree(&self) -> f64 {
        match self {
            Num(_) | Const(_) => 0.0,
            Var(_) => 1.0,
            Pow(p, n) => match **n {
                Num(n) => p.degree() * n,
                _ => 0.5,
            },
            Mul(p, q) => p.degree() + q.degree(),
            Div(p, q) => p.degree() - q.degree(),
            _ => 0.4,
        }
    }
}

fn times(k: f64, x: X) -> X {
    match x {
        Num(n) => Num(n * k),
        x if k == 1.0 => x,
        x if k == -1.0 => Neg(b(x)),
        x if k < 0.0 => Neg(b(Mul(b(Num(-k)), b(x)))),
        x => Mul(b(Num(k)), b(x)),
    }
}

pub(super) fn push(out: &mut Vec<(X, f64, String)>, x: X, n: f64) {
    let key = x.write();
    match out.iter_mut().find(|f| f.2 == key) {
        Some(f) => f.1 += n,
        None => out.push((x, n, key)),
    }
}
