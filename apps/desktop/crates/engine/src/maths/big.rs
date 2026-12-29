//! Whole numbers of any size.

use crate::maths::expr::{F, X};

/// Base 10⁹, the smallest part first.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Big(Vec<u32>);
const BASE: u64 = 1_000_000_000;
const LIMIT: usize = 1200;

impl Big {
    fn of(v: f64) -> Option<Big> {
        if v < 0.0 || v.fract() != 0.0 || v >= 9e15 {
            return None;
        }
        let n = v as u64;
        Some(Big(vec![(n % BASE) as u32, (n / BASE % BASE) as u32, (n / BASE / BASE) as u32]).trim())
    }

    fn trim(mut self) -> Big {
        while self.0.len() > 1 && self.0.last() == Some(&0) {
            self.0.pop();
        }
        self
    }

    fn add(&self, o: &Big) -> Big {
        let mut v = Vec::new();
        let mut carry = 0;
        for i in 0..self.0.len().max(o.0.len()) + 1 {
            let s = carry + *self.0.get(i).unwrap_or(&0) as u64 + *o.0.get(i).unwrap_or(&0) as u64;
            v.push((s % BASE) as u32);
            carry = s / BASE;
        }
        Big(v).trim()
    }

    fn sub(&self, o: &Big) -> Option<Big> {
        let mut v = Vec::new();
        let mut borrow = 0i64;
        for i in 0..self.0.len().max(o.0.len()) {
            let mut s = *self.0.get(i).unwrap_or(&0) as i64 - *o.0.get(i).unwrap_or(&0) as i64 - borrow;
            borrow = (s < 0) as i64;
            s += borrow * BASE as i64;
            v.push(s as u32);
        }
        (borrow == 0).then(|| Big(v).trim())
    }

    fn mul(&self, o: &Big) -> Option<Big> {
        if self.0.len() + o.0.len() > LIMIT {
            return None;
        }
        let mut v = vec![0u64; self.0.len() + o.0.len() + 1];
        for (i, a) in self.0.iter().enumerate() {
            let mut carry = 0;
            for (j, c) in o.0.iter().enumerate() {
                let s = v[i + j] + *a as u64 * *c as u64 + carry;
                v[i + j] = s % BASE;
                carry = s / BASE;
            }
            v[i + o.0.len()] += carry;
        }
        Some(Big(v.into_iter().map(|x| x as u32).collect()).trim())
    }

    pub(super) fn digits(&self) -> String {
        let mut s = self.0.last().unwrap_or(&0).to_string();
        for p in self.0.iter().rev().skip(1) {
            s += &format!("{p:09}");
        }
        s
    }
}

pub(super) fn big(x: &X) -> Option<Big> {
    match x {
        X::Num(n) => Big::of(*n),
        X::Add(a, b) => Some(big(a)?.add(&big(b)?)),
        X::Sub(a, b) => big(a)?.sub(&big(b)?),
        X::Mul(a, b) => big(a)?.mul(&big(b)?),
        X::Pow(a, b) => {
            let (mut base, n) = (big(a)?, b.eval(&[]));
            if n.fract() != 0.0 || !(0.0..=40000.0).contains(&n) {
                return None;
            }
            let (mut n, mut r) = (n as u32, Big(vec![1]));
            while n > 0 {
                if n & 1 == 1 {
                    r = r.mul(&base)?;
                }
                n >>= 1;
                if n > 0 {
                    base = base.mul(&base)?;
                }
            }
            Some(r)
        }
        X::Call(F::Fact, v) => {
            let n = v[0].eval(&[]);
            if n.fract() != 0.0 || !(0.0..=3000.0).contains(&n) {
                return None;
            }
            (1..=n as u32).try_fold(Big(vec![1]), |r, k| r.mul(&Big(vec![k])))
        }
        _ => None,
    }
}
