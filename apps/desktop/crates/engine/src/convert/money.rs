//! Money, by the rates of the day.

use super::{say, split};
use super::units::neat;
use crate::maths::Answer;
use crate::maths::expr::{number, plain, read};
use crate::net::Rates;
use crate::time::Date;

/// Code, sign, name, and other words for it.
#[rustfmt::skip]
const MONEY: &[(&str, &str, &str, &[&str])] = &[
    ("USD","$","US dollar",&["dollar","dollars","bucks","us dollars"]),("EUR","€","Euro",&["euro","euros"]),("GBP","£","British pound",&["quid","sterling","british pounds","pounds sterling"]),("JPY","¥","Japanese yen",&["yen"]),
    ("CHF","CHF","Swiss franc",&["franc","francs","swiss francs"]),("CAD","CA$","Canadian dollar",&["canadian dollars"]),("AUD","A$","Australian dollar",&["australian dollars"]),("NZD","NZ$","New Zealand dollar",&[]),("CNY","CN¥","Chinese yuan",&["yuan","rmb","renminbi"]),
    ("INR","₹","Indian rupee",&["rupee","rupees"]),("KRW","₩","South Korean won",&["won"]),("SEK","SEK","Swedish krona",&["krona","kronor"]),("NOK","NOK","Norwegian krone",&["kroner"]),("DKK","DKK","Danish krone",&[]),("PLN","PLN","Polish zloty",&["zloty"]),
    ("CZK","CZK","Czech koruna",&["koruna"]),("HUF","HUF","Hungarian forint",&["forint"]),("RON","RON","Romanian leu",&[]),("TRY","₺","Turkish lira",&["lira"]),("ILS","₪","Israeli shekel",&["shekel","shekels"]),("ZAR","R","South African rand",&["rand"]),
    ("BRL","R$","Brazilian real",&["reais"]),("MXN","MX$","Mexican peso",&["peso","pesos"]),("SGD","S$","Singapore dollar",&[]),("HKD","HK$","Hong Kong dollar",&[]),("THB","฿","Thai baht",&["baht"]),("IDR","IDR","Indonesian rupiah",&["rupiah"]),
    ("MYR","MYR","Malaysian ringgit",&["ringgit"]),("PHP","₱","Philippine peso",&[]),("ISK","ISK","Icelandic króna",&[]),
];
type Money<'a> = (&'a str, &'a str, &'a str, &'a [&'a str]);

/// The money a word means. One we have no words for goes by the code it has in
/// the rates.
fn money<'a>(w: &str, rates: Option<&'a Rates>) -> Option<Money<'a>> {
    let l = w.trim().to_lowercase();
    let known = MONEY.iter().find(|m| m.0.eq_ignore_ascii_case(&l) || m.1.to_lowercase() == l || m.2.to_lowercase() == l || m.3.contains(&l.as_str()));
    known.copied().or_else(|| rates?.list.iter().find(|r| r.0.eq_ignore_ascii_case(&l)).map(|(c, _)| (c.as_str(), c.as_str(), c.as_str(), [].as_slice())))
}

/// "$20", "20 usd", "1.5k eur".
fn sum<'a>(s: &str, rates: Option<&'a Rates>) -> Option<(f64, Money<'a>)> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_digit())?;
    let (cur, v) = if i > 0 && money(&s[..i], rates).is_some() {
        (money(&s[..i], rates)?, &s[i..])
    } else {
        let j = s.rfind(|c: char| c.is_ascii_digit() || ")%".contains(c))? + 1;
        let j = if s[j..].starts_with('k') && !s[j..].starts_with("kr") { j + 1 } else { j };
        (money(&s[j..], rates)?, &s[..j])
    };
    let (v, k) = v.strip_suffix('k').map_or((v, 1.0), |v| (v, 1000.0));
    let v = read(v).filter(|x| x.vars().is_empty())?.eval(&[]) * k;
    v.is_finite().then_some((v, cur))
}

fn cash(v: f64, m: Money) -> String {
    let d = if v.abs() >= 0.995 || v == 0.0 { 100.0 } else { 10000.0 };
    let r = (v * d).round() / d;
    let mut n = number(r);
    if r.fract() != 0.0 && n.rsplit('.').next().is_some_and(|f| f.len() == 1) {
        n.push('0');
    }
    if m.1.contains(|c: char| !c.is_alphabetic()) || m.1 == "R" { format!("{}{n}", m.1) } else { format!("{n} {}", m.0) }
}

/// Whether the text asks about money, and the answer if there are rates for it.
pub fn currency(text: &str, rates: Option<&Rates>, home: &str) -> Option<Option<Answer>> {
    let (v, from, to) = split(text).into_iter().find_map(|(a, b)| {
        let to = money(b, rates)?;
        let (v, f) = sum(a, rates).or_else(|| money(a, rates).map(|m| (1.0, m)))?;
        Some((v, f, to))
    }).or_else(|| {
        let (v, f) = sum(text, rates)?;
        let to = money(home, rates).filter(|h| h.0 != f.0).or_else(|| money(if f.0 == "EUR" { "USD" } else { "EUR" }, rates))?;
        Some((v, f, to))
    })?;
    let Some(r) = rates else { return Some(None) };
    let (a, b) = (r.get(from.0)?, r.get(to.0)?);
    let out = v / a * b;
    let mut ans = say(cash(v, from), cash(out, to), plain((out * 100.0).round() / 100.0), "Currency");
    ans.forms.push(("Rate".into(), format!("1 {} = {} {}", from.0, number(neat(b / a)), to.0)));
    for c in ["USD", "EUR", "GBP", "JPY", "CHF", "CAD", "AUD", "INR"].iter().filter(|c| **c != from.0 && **c != to.0).take(5) {
        if let (Some(m), Some(x)) = (money(c, rates), r.get(c)) {
            ans.forms.push((m.2.into(), cash(v / a * x, m)));
        }
    }
    ans.forms.push(("Rates of".into(), Date::parse(&r.day).map_or(r.day.clone(), |d| d.long())));
    Some(Some(ans))
}
