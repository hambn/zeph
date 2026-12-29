//! Complex numbers.

use super::tidy;
use crate::maths::{Answer, exactly, make};
use crate::maths::expr::{F, X, number};

type C = (f64, f64);

fn plus(a: C, b: C) -> C {
    (a.0 + b.0, a.1 + b.1)
}

fn minus(a: C, b: C) -> C {
    (a.0 - b.0, a.1 - b.1)
}

fn times(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn over(a: C, b: C) -> C {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

fn exp(a: C) -> C {
    (a.0.exp() * a.1.cos(), a.0.exp() * a.1.sin())
}

pub(super) fn ln(a: C) -> C {
    (a.0.hypot(a.1).ln(), a.1.atan2(a.0))
}

fn raise(a: C, b: C) -> C {
    if b.1 == 0.0 && b.0.fract() == 0.0 && b.0.abs() <= 1000.0 {
        let r = (0..b.0.abs() as u32).fold((1.0, 0.0), |r, _| times(r, a));
        return if b.0 < 0.0 { over((1.0, 0.0), r) } else { r };
    }
    if a == (0.0, 0.0) { a } else { exp(times(b, ln(a))) }
}

fn worked(x: &X) -> Option<C> {
    Some(match x {
        X::Var('i') => (0.0, 1.0),
        X::Var(_) => return None,
        X::Num(_) | X::Const(_) => (x.eval(&[]), 0.0),
        X::Neg(a) => worked(a).map(|a| (0.0 - a.0, 0.0 - a.1))?,
        X::Percent(a) => worked(a).map(|a| (a.0 / 100.0, a.1 / 100.0))?,
        X::Add(a, b) => plus(worked(a)?, worked(b)?),
        X::Sub(a, b) => minus(worked(a)?, worked(b)?),
        X::Mul(a, b) => times(worked(a)?, worked(b)?),
        X::Div(a, b) => over(worked(a)?, worked(b)?),
        X::Pow(a, b) => raise(worked(a)?, worked(b)?),
        X::Call(f, v) if v.len() == 1 => {
            let a = worked(&v[0])?;
            match f {
                F::Sqrt => raise(a, (0.5, 0.0)),
                F::Exp => exp(a),
                F::Ln => ln(a),
                F::Abs => (a.0.hypot(a.1), 0.0),
                F::Sin => (a.0.sin() * a.1.cosh(), a.0.cos() * a.1.sinh()),
                F::Cos => (a.0.cos() * a.1.cosh(), -a.0.sin() * a.1.sinh()),
                _ if a.1 == 0.0 => (f.of(&[a.0]), 0.0),
                _ => return None,
            }
        }
        X::Call(f, v) => (f.of(&v.iter().map(|x| worked(x).filter(|a| a.1 == 0.0).map(|a| a.0)).collect::<Option<Vec<_>>>()?), 0.0),
    })
}

fn show(a: C) -> String {
    let (re, im) = (tidy(a.0), tidy(a.1));
    let part = match exactly(im.abs()) {
        p if p == "1" => "i".to_string(),
        p if p.contains('/') => format!("({p})i"),
        p => format!("{p}i"),
    };
    match (re == 0.0, im == 0.0) {
        (_, true) => exactly(re),
        (true, _) => format!("{}{part}", if im < 0.0 { "−" } else { "" }),
        _ => format!("{} {} {part}", exactly(re), if im < 0.0 { "−" } else { "+" }),
    }
}

/// The value where real numbers do not reach.
pub fn complex(x: &X) -> Option<Answer> {
    let a = worked(x)?;
    if !a.0.is_finite() || !a.1.is_finite() {
        return None;
    }
    let size = a.0.hypot(a.1);
    let mut out = make(x.write(), show(a), "Complex number");
    if tidy(a.1) != 0.0 {
        let turn = a.1.atan2(a.0);
        out = out.form("Decimals", format!("{} {} {}i", number(tidy(a.0)), if a.1 < 0.0 { "−" } else { "+" }, number(tidy(a.1.abs())))).form("Size", exactly(tidy(size))).form("Angle", format!("{}°", number(tidy(turn.to_degrees())))).form("Conjugate", show((a.0, -a.1))).form("Upside down", show(over((1.0, 0.0), a)));
        out.forms.retain(|f| f.1 != out.result);
    }
    Some(out)
}
