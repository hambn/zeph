//! Matrices.

use super::{tidy, told};
use super::lists::numbers;
use crate::maths::{Answer, make, root_list};
use crate::maths::expr::{fraction, number, plain};
pub type M = Vec<Vec<f64>>;
#[derive(Clone, Debug)]
enum V {
    N(f64),
    M(M),
    /// A finished answer that nothing more can be done with.
    T(String),
}

fn wide(m: &M) -> usize {
    m[0].len()
}

fn multiply(a: &M, b: &M) -> Option<M> {
    (wide(a) == b.len()).then(|| a.iter().map(|r| (0..wide(b)).map(|j| r.iter().zip(b).map(|(x, y)| x * y[j]).sum()).collect()).collect())
}

pub fn turn(m: &M) -> M {
    (0..wide(m)).map(|j| m.iter().map(|r| r[j]).collect()).collect()
}

/// To steps, by Gauss: what is left, how many rows count, and the determinant.
fn steps(m: &M) -> (M, usize, f64) {
    let mut a = m.clone();
    let (h, w) = (a.len(), wide(&a));
    let (mut row, mut det) = (0, 1.0);
    for j in 0..w {
        if row == h {
            break;
        }
        let p = (row..h).max_by(|x, y| a[*x][j].abs().total_cmp(&a[*y][j].abs())).unwrap_or(row);
        if a[p][j].abs() < 1e-12 {
            det = 0.0;
            continue;
        }
        if p != row {
            a.swap(p, row);
            det = -det;
        }
        let top = a[row].clone();
        det *= top[j];
        for (i, r) in a.iter_mut().enumerate() {
            let k = r[j] / top[j];
            if i == row {
                r.iter_mut().for_each(|x| *x /= top[j]);
            } else {
                r.iter_mut().zip(&top).for_each(|(x, t)| *x -= k * t);
            }
        }
        row += 1;
    }
    (a, row, if row < h { 0.0 } else { det })
}

fn invert(m: &M) -> Option<M> {
    let n = m.len();
    if wide(m) != n || steps(m).1 < n {
        return None;
    }
    let both: M = m.iter().enumerate().map(|(i, r)| r.iter().copied().chain((0..n).map(|j| (i == j) as u8 as f64)).collect()).collect();
    Some(steps(&both).0.into_iter().map(|r| r[n..].to_vec()).collect())
}

/// By Faddeev and Le Verrier: the polynomial whose zeros they are.
fn own_values(m: &M) -> Option<String> {
    let n = m.len();
    if n != wide(m) || n > 4 {
        return None;
    }
    let one = |k: f64| -> M { (0..n).map(|i| (0..n).map(|j| if i == j { k } else { 0.0 }).collect()).collect() };
    let mut p = vec![0.0; n + 1];
    p[n] = 1.0;
    let mut b = one(1.0);
    for k in 1..=n {
        let ab = multiply(m, &b)?;
        let c = -(0..n).map(|i| ab[i][i]).sum::<f64>() / k as f64;
        p[n - k] = tidy(c);
        b = ab.iter().zip(one(c)).map(|(x, y)| x.iter().zip(y).map(|(x, y)| x + y).collect()).collect();
    }
    let r = root_list(&p);
    (!r.is_empty()).then(|| r.join(", "))
}

fn cell(v: f64) -> String {
    let v = tidy(v);
    match fraction(v) {
        Some((p, q)) if q > 1.0 && q < 200.0 => format!("{}/{}", plain(p), plain(q)).replace('-', "−"),
        _ => number((v * 1e6).round() / 1e6),
    }
}

/// On one line, as it is typed.
pub fn line(m: &M) -> String {
    format!("[{}]", m.iter().map(|r| r.iter().map(|x| cell(*x)).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join("; "))
}

fn block(m: &M) -> String {
    m.iter().map(|r| r.iter().map(|x| cell(*x)).collect::<Vec<_>>().join("\u{2003}")).collect::<Vec<_>>().join("\n")
}

struct Reader<'a> {
    t: &'a str,
}

impl Reader<'_> {
    fn next(&mut self) -> Option<char> {
        self.t = self.t.trim_start();
        self.t.chars().next()
    }

    fn eat(&mut self, w: &str) -> bool {
        self.next();
        let yes = self.t.strip_prefix(w);
        self.t = yes.unwrap_or(self.t);
        yes.is_some()
    }

    fn sum(&mut self) -> Option<V> {
        let mut l = self.product()?;
        loop {
            let k = if self.eat("+") { 1.0 } else if self.eat("-") || self.eat("−") { -1.0 } else { return Some(l) };
            l = match (l, self.product()?) {
                (V::N(a), V::N(b)) => V::N(a + k * b),
                (V::M(a), V::M(b)) if a.len() == b.len() && wide(&a) == wide(&b) => V::M(a.iter().zip(&b).map(|(x, y)| x.iter().zip(y).map(|(x, y)| x + k * y).collect()).collect()),
                _ => return None,
            };
        }
    }

    fn product(&mut self) -> Option<V> {
        let mut l = self.power()?;
        loop {
            let divide = self.eat("/");
            if !divide && !(self.eat("*") || self.eat("×") || self.eat("·")) && !self.next().is_some_and(|c| c == '[' || c == '(' || c.is_alphabetic()) {
                return Some(l);
            }
            let r = self.power()?;
            let scale = |m: &M, k: f64| V::M(m.iter().map(|r| r.iter().map(|x| x * k).collect()).collect());
            l = match (&l, &r, divide) {
                (V::N(a), V::N(b), false) => V::N(a * b),
                (V::N(a), V::N(b), true) => V::N(a / b),
                (V::M(m), V::N(k), false) | (V::N(k), V::M(m), false) => scale(m, *k),
                (V::M(m), V::N(k), true) => scale(m, 1.0 / k),
                (V::M(a), V::M(b), false) => match multiply(a, b) {
                    Some(m) => V::M(m),
                    None => return Some(V::T(format!("{} × {} and {} × {} do not fit", a.len(), wide(a), b.len(), wide(b)))),
                },
                _ => return None,
            };
        }
    }

    fn power(&mut self) -> Option<V> {
        let mut v = self.one()?;
        loop {
            if self.eat("'") || self.eat("ᵀ") || self.eat("^t") {
                let V::M(m) = v else { return None };
                v = V::M(turn(&m));
            } else if self.eat("^") {
                let less = self.eat("-") || self.eat("−");
                let n = self.digits()? * if less { -1.0 } else { 1.0 };
                v = match v {
                    V::N(a) => V::N(a.powf(n)),
                    V::M(m) if n.fract() == 0.0 && n.abs() <= 200.0 && m.len() == wide(&m) => {
                        let m = if n < 0.0 { invert(&m)? } else { m };
                        let one: M = (0..m.len()).map(|i| (0..m.len()).map(|j| (i == j) as u8 as f64).collect()).collect();
                        V::M((0..n.abs() as u32).try_fold(one, |r, _| multiply(&r, &m))?)
                    }
                    _ => return None,
                };
            } else {
                return Some(v);
            }
        }
    }

    fn digits(&mut self) -> Option<f64> {
        self.next();
        let n = self.t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(self.t.len());
        let v = self.t[..n].parse().ok()?;
        self.t = &self.t[n..];
        Some(v)
    }

    fn one(&mut self) -> Option<V> {
        match self.next()? {
            '-' | '−' => {
                let _ = self.eat("-") || self.eat("−");
                Some(match self.power()? {
                    V::N(a) => V::N(-a),
                    V::M(m) => V::M(m.iter().map(|r| r.iter().map(|x| -x).collect()).collect()),
                    t => t,
                })
            }
            '(' => {
                self.eat("(");
                let v = self.sum()?;
                self.eat(")").then_some(v)
            }
            '[' => {
                // As far as the bracket that closes this one.
                let mut deep = 0;
                let end = self.t.char_indices().find(|(_, c)| {
                    deep += (*c == '[') as i32 - (*c == ']') as i32;
                    deep == 0
                })?.0;
                let inside = self.t[1..end].to_string();
                self.t = &self.t[end + 1..];
                let inside = if inside.trim_start().starts_with('[') { inside.trim().trim_start_matches('[').trim_end_matches(']').replace("],", ";").replace("] ,", ";").replace(['[', ']'], " ") } else { inside };
                let m: M = inside.split([';', '\n']).filter(|r| !r.trim().is_empty()).map(numbers).collect::<Option<M>>()?;
                (!m.is_empty() && m.len() <= 12 && wide(&m) > 0 && wide(&m) <= 12 && m.iter().all(|r| r.len() == wide(&m))).then_some(V::M(m))
            }
            c if c.is_ascii_digit() || c == '.' => self.digits().map(V::N),
            c if c.is_alphabetic() => {
                let n = self.t.find(|c: char| !c.is_alphabetic()).unwrap_or(self.t.len());
                let w = self.t[..n].to_string();
                self.t = &self.t[n..];
                if self.next() == Some('o') {
                    self.eat("of ");
                }
                let V::M(m) = self.one()? else { return None };
                let square = m.len() == wide(&m);
                Some(match w.as_str() {
                    "det" | "determinant" if square => V::N(tidy(steps(&m).2)),
                    "inv" | "inverse" | "invert" if square => invert(&m).map_or(V::T("It has no inverse".into()), V::M),
                    "transpose" | "transposed" => V::M(turn(&m)),
                    "rank" => V::N(steps(&m).1 as f64),
                    "rref" | "reduce" => V::M(steps(&m).0),
                    "trace" if square => V::N((0..m.len()).map(|i| m[i][i]).sum()),
                    "eigenvalues" | "eigenvalue" if square => V::T(own_values(&m).unwrap_or_else(|| "Too large for this".into())),
                    "det" | "determinant" | "inv" | "inverse" | "trace" | "eigenvalues" => V::T("Only for square ones".into()),
                    _ => return None,
                })
            }
            _ => None,
        }
    }
}

pub fn answer(t: &str) -> Option<Answer> {
    let mut r = Reader { t };
    let v = r.sum()?;
    if r.next().is_some() {
        return None;
    }
    Some(match v {
        V::N(v) => told(t, tidy(v), "Matrix"),
        V::T(s) => make(t, s, "Matrix"),
        V::M(m) => {
            let mut a = make(t, block(&m), "Matrix");
            a.copy = line(&m).replace('−', "-");
            a = a.form("On one line", line(&m)).form("Size", format!("{} × {}", m.len(), wide(&m)));
            if m.len() == wide(&m) && m.len() > 1 {
                a = a.form("Determinant", cell(steps(&m).2)).form("Inverse", invert(&m).map_or("None".into(), |m| line(&m)));
                if let Some(e) = own_values(&m) {
                    a = a.form("Eigenvalues", e);
                }
            }
            a.form("Transposed", line(&turn(&m))).form("Rank", number(steps(&m).1 as f64))
        }
    })
}
