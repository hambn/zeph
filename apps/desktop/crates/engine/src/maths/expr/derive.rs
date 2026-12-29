//! What an expression changes by.

use super::{F, b};
use super::X::{self, *};

impl X {
    /// The derivative, not yet simplified.
    pub fn derive(&self, x: char) -> Option<X> {
        if !self.has(x) {
            return Some(Num(0.0));
        }
        let mul = |p: X, q: X| Mul(b(p), b(q));
        let num = |n: f64| Num(n);
        let sq = |p: &X| Pow(b(p.clone()), b(Num(2.0)));
        Some(match self {
            Num(_) | Const(_) => num(0.0),
            Var(_) => num(1.0),
            Neg(a) => Neg(b(a.derive(x)?)),
            Percent(a) => Div(b(a.derive(x)?), b(num(100.0))),
            Add(p, q) => Add(b(p.derive(x)?), b(q.derive(x)?)),
            Sub(p, q) => Sub(b(p.derive(x)?), b(q.derive(x)?)),
            Mul(p, q) => Add(b(mul(p.derive(x)?, *q.clone())), b(mul(*p.clone(), q.derive(x)?))),
            Div(p, q) if !q.has(x) => Div(b(p.derive(x)?), q.clone()),
            Div(p, q) => Div(b(Sub(b(mul(p.derive(x)?, *q.clone())), b(mul(*p.clone(), q.derive(x)?)))), b(sq(q))),
            Pow(p, n) if !n.has(x) => mul(mul(*n.clone(), Pow(p.clone(), b(Sub(n.clone(), b(num(1.0)))))), p.derive(x)?),
            Pow(p, n) if !p.has(x) => mul(mul(self.clone(), Call(F::Ln, vec![*p.clone()])), n.derive(x)?),
            Pow(p, n) => mul(self.clone(), mul(*n.clone(), Call(F::Ln, vec![*p.clone()])).derive(x)?),
            Call(f, v) if v.len() == 1 || *f == F::Log => {
                let u = v[0].clone();
                let call = |f: F| Call(f, vec![u.clone()]);
                let over = |q: X| Div(b(num(1.0)), b(q));
                let outer = match f {
                    F::Sin => call(F::Cos),
                    F::Cos => Neg(b(call(F::Sin))),
                    F::Tan => over(sq(&call(F::Cos))),
                    F::Sec => mul(call(F::Sec), call(F::Tan)),
                    F::Csc => Neg(b(mul(call(F::Csc), call(F::Cot)))),
                    F::Cot => Neg(b(over(sq(&call(F::Sin))))),
                    F::Asin => over(Call(F::Sqrt, vec![Sub(b(num(1.0)), b(sq(&u)))])),
                    F::Acos => Neg(b(over(Call(F::Sqrt, vec![Sub(b(num(1.0)), b(sq(&u)))])))),
                    F::Atan => over(Add(b(sq(&u)), b(num(1.0)))),
                    F::Sinh => call(F::Cosh),
                    F::Cosh => call(F::Sinh),
                    F::Tanh => over(sq(&call(F::Cosh))),
                    F::Asinh => over(Call(F::Sqrt, vec![Add(b(sq(&u)), b(num(1.0)))])),
                    F::Acosh => over(Call(F::Sqrt, vec![Sub(b(sq(&u)), b(num(1.0)))])),
                    F::Atanh => over(Sub(b(num(1.0)), b(sq(&u)))),
                    F::Sqrt => over(mul(num(2.0), call(F::Sqrt))),
                    F::Cbrt => over(mul(num(3.0), sq(&call(F::Cbrt)))),
                    F::Exp => call(F::Exp),
                    F::Ln => over(u.clone()),
                    F::Log => {
                        let base = v.get(1).cloned().unwrap_or(num(10.0));
                        if base.has(x) {
                            return None;
                        }
                        over(mul(u.clone(), Call(F::Ln, vec![base])))
                    }
                    F::Log2 => over(mul(u.clone(), Call(F::Ln, vec![num(2.0)]))),
                    F::Abs => call(F::Sign),
                    _ => return None,
                };
                mul(outer, v[0].derive(x)?)
            }
            Call(..) => return None,
        })
    }
}
