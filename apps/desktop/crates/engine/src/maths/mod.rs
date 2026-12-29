//! Answers to sums, equations and questions about functions.

mod algebra;
mod big;
mod calculus;
mod equations;
pub mod expr;
mod forms;
pub mod plot;
mod topics;
pub use calculus::area;
pub use equations::{scan, zeros};
pub use forms::forms;
pub(crate) use equations::root_list;
pub(crate) use forms::{exactly, factors_text, primes, roman};

use algebra::{factor, rewrite, series};
use big::big;
use calculus::{derivative, integral, limit};
use equations::equation;
use expr::{X, is_named, number, plain, pretty, raised, read};
use forms::{closed, prime, share};

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Answer {
    /// What was understood of the question.
    pub asked: String,
    pub result: String,
    /// The result as another program would want it.
    pub copy: String,
    pub kind: &'static str,
    /// Other ways to put it, with their names.
    pub forms: Vec<(String, String)>,
}

/// An answer to anything about maths. `ans` is what "ans" stands for.
pub fn answer(text: &str, ans: f64) -> Option<Answer> {
    let t = text.trim().trim_end_matches(['=', '?']).trim();
    let low = t.to_lowercase();
    if low.is_empty() || low.len() > 1000 {
        return None;
    }
    let after = |p: &[&str]| p.iter().find_map(|p| low.strip_prefix(p).map(str::trim));
    if let Some(r) = after(&["solve for x ", "solve "]).filter(|r| !r.contains(['<', '>', '≤', '≥'])) {
        return equation(r.trim_end_matches(" for x"));
    }
    if let Some(r) = after(&["derivative of ", "differentiate ", "derive ", "d/dx "]) {
        return derivative(r.trim_start_matches("y = "));
    }
    if let Some(r) = after(&["integral of ", "integrate ", "∫"]) {
        return integral(r);
    }
    if let Some(r) = after(&["limit of ", "limit ", "lim "]) {
        return limit(r);
    }
    if let Some(r) = after(&["expand ", "simplify "]) {
        return rewrite(r, low.starts_with("expand"));
    }
    if let Some(r) = after(&["factor ", "factorise ", "factorize ", "factors of ", "prime factors of "]) {
        return factor(r);
    }
    if let Some(r) = low.strip_prefix("is ").and_then(|r| r.trim_end_matches(" number").trim_end_matches(" a").strip_suffix(" prime")) {
        return prime(value(r)?);
    }
    if let Some((r, all)) = low.trim_start_matches("what ").trim_start_matches("percent ").trim_start_matches("is ").split_once(" as a percentage of ").or_else(|| low.split_once(" as a % of ")).or_else(|| low.split_once(" as % of ")).or_else(|| low.split_once(" out of ")) {
        return share(value(r)?, value(all)?);
    }
    if let Some(r) = low.strip_prefix("sum of ").or_else(|| low.strip_prefix("product of ")).filter(|r| r.contains(" from ")) {
        return series(r, low.starts_with("sum"));
    }
    if let Some(a) = topics::answer(&low) {
        return Some(a);
    }
    if low.contains('=') {
        return equation(&low);
    }
    let low = [" degrees", " degree", " deg"].iter().fold(low, |l, w| replace_word(&l, w, "°"));
    let low = replace_word(&low, "ans", &format!("({})", plain(ans)));
    let bare = low.trim_start_matches("what is ").trim_start_matches("what's ").trim_start_matches("calculate ");
    if date_like(bare) {
        return None;
    }
    let x = read(bare)?;
    match x.vars()[..] {
        [] => evaluate(&x),
        ['i'] if bare != "i" => topics::complex(&x),
        _ => None,
    }
}

/// Whether text is a sum and not a word that could be read as one.
pub fn looks(text: &str) -> bool {
    let t = text.trim();
    let low = t.to_lowercase();
    let first = low.split(' ').next().unwrap_or("");
    if t.len() > 2 && ["solve", "derivative", "integral", "integrate", "factor", "expand", "simplify", "differentiate", "limit", "sqrt", "sum", "product", "√"].iter().any(|w| first.starts_with(w)) {
        return true;
    }
    if low.starts_with("is ") && low.ends_with(" prime") {
        return true;
    }
    let digit = t.contains(|c: char| c.is_ascii_digit());
    let number = t.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',');
    if number || date_like(t) {
        return false;
    }
    let op = t.contains(['+', '*', '/', '^', '×', '÷', '!', '%', '=', '√', '−', '-', '(', '°', '<', '>']);
    let word = [" of ", " mod ", " off ", " on ", " plus ", " minus ", " times ", " choose ", " divided ", " xor ", " and ", " or ", " squared", " cubed", " out ", " as "].iter().any(|w| low.contains(w)) || low.starts_with("0x") || low.starts_with("0b") || low.starts_with("0o");
    let call = t.contains('(') && t.contains(')') && ["pi", "π", "e"].iter().any(|k| low.contains(k));
    if low.contains('=') && is_named(&low) && topics::answer(&low).is_none() {
        return false;
    }
    if t.contains(['(', '^']) && low.split_once('=').is_some_and(|(l, r)| [l, r].iter().filter_map(|s| read(s)).map(|x| x.vars().len()).collect::<Vec<_>>() == [1, 1]) {
        return true;
    }
    if (digit || t.starts_with(['i', 'r', 'R', '['])) && topics::answer(&low).is_some() {
        return true;
    }
    (digit && (op || word || (low.starts_with(|c: char| c.is_alphabetic()) || low.ends_with("pi") || low.ends_with('π')) && read(&low).is_some_and(|x| x.vars().is_empty()))) || call
}

fn date_like(t: &str) -> bool {
    let p: Vec<&str> = t.split(['-', '/', '.']).collect();
    p.len() == 3 && p.iter().all(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())) && (p[0].len() == 4 || p[2].len() == 4)
}

fn replace_word(s: &str, w: &str, by: &str) -> String {
    if !s.contains(w) {
        return s.into();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(w) {
        let alone = !rest[..i].ends_with(char::is_alphabetic) && !rest[i + w.len()..].starts_with(char::is_alphabetic);
        out.push_str(&rest[..i]);
        out.push_str(if alone { by } else { w });
        rest = &rest[i + w.len()..];
    }
    out + rest
}

pub(crate) fn value(s: &str) -> Option<f64> {
    Some(read(s)?.eval(&[])).filter(|v| v.is_finite())
}

pub(crate) fn make(asked: impl Into<String>, result: impl Into<String>, kind: &'static str) -> Answer {
    let result = result.into();
    Answer { asked: asked.into(), copy: result.replace('−', "-"), result, kind, forms: Vec::new() }
}

impl Answer {
    pub(crate) fn form(mut self, name: &str, v: impl Into<String>) -> Answer {
        self.forms.push((name.into(), v.into()));
        self
    }
}

fn evaluate(x: &X) -> Option<Answer> {
    let v = x.eval(&[]);
    let asked = x.write();
    let whole = v.abs() >= 9e15 || v.is_infinite();
    let exact = whole.then(|| big(x)).flatten();
    if let Some(e) = &exact {
        let digits = e.digits();
        let n = digits.len();
        let short = if n > 21 {
            let head: String = digits[..13].to_string();
            let m = format!("{}.{}", &head[..1], &head[1..13]);
            format!("{} × 10{}", m.trim_end_matches('0').trim_end_matches('.'), raised(n as i64 - 1))
        } else {
            pretty(&digits)
        };
        let mut a = make(asked, short, "Exact");
        a.copy = digits.clone();
        if n > 21 {
            a = a.form("Digits", number(n as f64)).form("In full", digits);
        }
        return Some(a);
    }
    if v.is_nan() {
        let why = match x {
            X::Div(_, d) if d.eval(&[]) == 0.0 => "Cannot divide by zero",
            _ => match topics::complex(x) {
                Some(a) => return Some(a),
                None => "Not a real number",
            },
        };
        return Some(make(asked, why, "Undefined"));
    }
    if v.is_infinite() {
        return Some(make(asked, if has_zero_divisor(x) { "Cannot divide by zero" } else { "Too large" }, "Undefined"));
    }
    let mut a = make(asked, number(v), "Result");
    a.copy = plain(v);
    a.forms = forms(v);
    // An exact form, where the decimals hide one.
    if let Some(e) = closed(v) {
        a.forms.insert(0, ("Exactly".into(), e));
    }
    Some(a)
}

fn has_zero_divisor(x: &X) -> bool {
    matches!(x, X::Div(_, d) if d.eval(&[]) == 0.0) || x.parts().into_iter().any(has_zero_divisor)
}

/// The letter a function is in.
fn letter(x: &X) -> Option<char> {
    match x.vars()[..] {
        [] => Some('x'),
        [c] => Some(c),
        _ if x.has('x') => Some('x'),
        _ => None,
    }
}

impl X {
    fn at_brackets(&self) -> String {
        match self {
            X::Add(..) | X::Sub(..) => format!("({})", self.write()),
            _ => self.write(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers() {
        for (q, want) in [
            ("2+2", "4"), ("0.1+0.2", "0.3"), ("1/3 + 1/6", "0.5"), ("2^100", "1.267650600228 × 10³⁰"), ("2^64 - 1", "18,446,744,073,709,551,615"), ("15% of 80", "12"),
            ("x^2 - 5x + 6 = 0", "x = 2, 3"), ("2x + 3 = 7", "x = 2"), ("x^2 = 2", "x = −√2, √2"), ("x^2 + x - 1 = 0", "x = −1/2 − √5/2, −1/2 + √5/2"), ("x^2 + 4 = 0", "x = −2i, 2i"),
            ("x^3 - 6x^2 + 11x - 6 = 0", "x = 1, 2, 3"), ("solve cos(x) = x", "x = 0.7390851332"), ("integral of x cos(x)", "x sin(x) + cos(x) + C"), ("integral of x ln(x)", "x² ln(x)/2 − 0.25x² + C"), ("sin(30 deg)", "0.5"), ("x + y = 5, x - y = 1", "x = 3, y = 2"), ("2^x = 32", "x = 5"),
            ("derivative of x^3", "3x²"), ("derivative of x^2 at 3", "6"), ("integral of x^2", "x³/3 + C"), ("integral of x^2 from 0 to 3", "9"), ("integral of e^(-x^2) from -inf to inf", "1.77245385091"),
            ("limit of sin(x)/x as x to 0", "1"), ("limit of (1+1/x)^x as x to infinity", "2.718281828459"), ("expand (x+1)^3", "x³ + 3x² + 3x + 1"), ("factor x^2 - 5x + 6", "(x − 2)(x − 3)"), ("factor 360", "2³ × 3² × 5"),
            ("is 97 prime", "Yes"), ("sum of n^2 for n from 1 to 10", "385"), ("30 out of 120", "25%"), ("1/0", "Cannot divide by zero"), ("sqrt(-1)", "i"), ("asin(2)", "Not a real number"), ("3 = 3", "True"), ("y = 2x + 1", "x = (y − 1)/2"), ("v = u + a t", "v = at + u"),
        ] {
            let a = answer(q, 0.0).unwrap_or_else(|| panic!("no answer to {q}"));
            assert_eq!(a.result, want, "{q}: {a:?}");
        }
        assert_eq!(answer("sin(pi/4)", 0.0).unwrap().forms[0].1, "√2/2");
        assert_eq!(answer("2 pi", 0.0).unwrap().forms[0].1, "2π");
        assert_eq!(answer("30!", 0.0).unwrap().copy, "265252859812191058636308480000000");
        assert_eq!(answer("ans * 2", 21.0).unwrap().result, "42");
    }

    #[test]
    fn tells_sums_from_words() {
        for s in ["2+2", "sqrt 16", "5!", "15% of 80", "sin(30°)", "x^2 = 4", "0xff", "2 pi", "derivative of x^2", "y = 2x + 1", "2x + 3 = 7", "v = 3u + 2at", "ab = 12", "x + y = 5, x - y = 1", "sin(x) = 0.5", "max(3, x) = 5", "xyz = 6"] {
            assert!(looks(s), "{s}");
        }
        for s in ["firefox", "2048", "7-zip", "2024-05-01", "e-mail", "c++", "pi", "note 3", "1password", "mp3", "a-b"] {
            assert!(!looks(s) || answer(s, 0.0).is_none(), "{s}");
        }
        // Settings of programs are no equations.
        for s in ["tcp-remote-port=4500", "port=4500", "ttl = 64", "log_level=3", "plutodebug=\"base\"", "index=5", "box=x", "max-age=3600", "size=2x"] {
            assert!((!looks(s) || answer(s, 0.0).is_none()) && !plot::looks(s), "{s}");
        }
    }
}
