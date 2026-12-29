use super::acts::MathsAct;
use super::graph::Plot;
use crate::item::{Act, Art, Details, Mode, Row, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;

/// The answer to a sum, with its other forms.
pub fn answer(a: &App, x: &engine::maths::Answer, r: &Row, d: &mut Details) {
    d.art = Art::Big(x.result.clone());
    d.title = String::new();
    d.about = x.asked.clone();
    d.facts = x.forms.clone();
    d.tags.push((Glyph::Sigma, x.kind.into(), None));
    d.acts.push(action(Glyph::Copy, "Copy result", "Enter", Act::Maths(MathsAct::Keep(x.asked.clone(), x.copy.clone(), false))));
    if x.copy.starts_with(|c: char| c.is_ascii_digit() || c == '-') {
        d.acts.push(action(Glyph::Sigma, "Go on with it", "Ctrl+Enter", Act::Maths(MathsAct::Keep(x.asked.clone(), x.copy.clone(), true))));
    }
    if x.kind == "Currency" {
        let old = a.features.convert.rates.as_ref().is_some_and(|r| r.old());
        let q = a.field.text.trim().to_string();
        d.acts.push(action(Glyph::Restart, if old { "Update the rates" } else { "Fetch the rates again" }, "", Act::Fetch(Mode::Convert, q)));
    }
    if let Some(s) = r.id.strip_prefix("sum:") {
        d.acts.push(action(Glyph::Trash, "Forget this sum", "Ctrl+Delete", Act::Maths(MathsAct::Forget(s.into()))));
    }
}

/// A graph: its controls when large, a small drawing otherwise.
pub fn graph(a: &mut App, q: &str, d: &mut Details) {
    d.art = Art::Graph(q.to_string());
    d.title = String::new();
    if a.graphing() {
        d.acts.push(action(Glyph::Copy, "Copy as a picture", "Enter", Act::Maths(MathsAct::CopyGraph(q.to_string()))));
        d.acts.push(action(Glyph::Plus, "Zoom in", "Up", Act::Maths(MathsAct::Zoom(1))));
        d.acts.push(action(Glyph::Minimize, "Zoom out", "Down", Act::Maths(MathsAct::Zoom(-1))));
        d.acts.push(action(Glyph::Restart, "Back to the start", "Ctrl+0", Act::Maths(MathsAct::Zoom(0))));
        return;
    }
    if a.features.maths.small.as_ref().is_none_or(|p| p.text != q) {
        a.features.maths.small = Plot::of(q, 0.62);
    }
    d.about = "Zoom, move and read values in the large view".into();
    d.acts.push(action(Glyph::Graph, "Open the graph", "Enter", Act::Type(Mode::Graph, q.to_string())));
    d.acts.push(action(Glyph::Copy, "Copy as a picture", "Ctrl+Enter", Act::Maths(MathsAct::CopyGraph(q.to_string()))));
}
