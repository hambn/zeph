use crate::features::convert::list::converted;
use crate::features::maths::help::MATHS;
use crate::item::{Mode, Row, What};
use crate::launcher::App;
use crate::launcher::rows::{List, examples, of};
use crate::prefs;
use engine::maths::{self, plot};

pub fn solved(x: maths::Answer) -> Row {
    // What takes several lines has them in the panel only.
    let title = if x.result.contains('\n') { x.forms.first().map(|f| f.1.clone()).unwrap_or_default() } else { x.result.clone() };
    of(Mode::Maths, title, x.asked.clone(), What::Answer(x))
}

pub fn graph(q: &str) -> Row {
    of(Mode::Graph, q, "Draw as a graph", What::Graph(q.into()))
}

pub fn sums(a: &App, q: &str) -> List {
    let mut rows = Vec::new();
    if !q.is_empty() {
        rows.extend(maths::answer(q, a.features.maths.ans).map(solved).or_else(|| converted(a, q)));
        if plot::read_all(q).is_some() && q.contains('x') {
            rows.push(graph(q));
        }
    }
    let mut heads = Vec::new();
    if !a.features.maths.sums.is_empty() {
        heads.push((rows.len(), "Earlier".to_string()));
        rows.extend(a.features.maths.sums.iter().map(|(asked, r)| {
            let mut x = maths::answer(asked, 0.0).filter(|_| !asked.to_lowercase().contains("ans")).map(solved).unwrap_or_else(|| solved(maths::Answer { asked: asked.clone(), result: r.clone(), copy: r.clone(), kind: "Result", forms: Vec::new() }));
            x.id = format!("sum:{asked}");
            x
        }));
    } else if q.is_empty() {
        heads.push((0, "Try".into()));
        rows = examples(Mode::Maths, MATHS[0].1);
    }
    (rows, heads)
}

pub fn graphs(a: &App, q: &str) -> List {
    if !q.is_empty() {
        return (a.features.maths.plot.iter().map(|p| graph(&p.text)).collect(), Vec::new());
    }
    (examples(Mode::Graph, MATHS[1].1), vec![(0, "Try".into())])
}

pub fn tabs(a: &App) -> Vec<String> {
    if a.field.text.trim().is_empty() { MATHS.iter().map(|t| t.0.to_string()).collect() } else { vec!["Answer".into(), "Graph".into()] }
}

pub fn rows(a: &App, q: &str) -> List {
    match a.graphing() {
        true => graphs(a, q),
        false if a.tab > 1 && q.is_empty() => MATHS.get(a.tab).map_or_else(Default::default, |t| (examples(Mode::Maths, t.1), vec![(0, "Try".into())])),
        false => sums(a, q),
    }
}

/// A sum or a function typed on the first page.
pub fn answer(a: &App, text: &str, out: &mut Vec<Row>) {
    if !a.has(Mode::Maths) {
        return;
    }
    let sum = if prefs::on(&a.set, "maths.home") && maths::looks(text) { maths::answer(text, a.features.maths.ans) } else { None };
    let mut own: Vec<Row> = sum.map(solved).into_iter().collect();
    if plot::looks(text) {
        // “y = 2x + 1” asks for its line before its other forms.
        let first = text.split_once('=').is_some_and(|(l, _)| matches!(l.trim(), "y" | "r" | "f(x)"));
        own.insert(if first { 0 } else { own.len() }, graph(text));
    }
    out.splice(0..0, own);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maths_can_do_what_it_offers() {
        let bad: Vec<_> = MATHS.iter().flat_map(|t| t.1.iter().map(move |e| (t.0, e.0))).filter(|(tab, t)| match *tab {
            "Graph" => plot::read_all(t).is_none(),
            _ => maths::answer(t, 0.0).is_none_or(|x| x.result.contains("Not ")) || !maths::looks(t),
        }).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }
}
