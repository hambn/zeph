//! What a key or a click does.

use super::drawing;
use super::graph::{self, Plot};
use crate::item::{Act, Mode};
use crate::launcher::App;
use crate::launcher::act::run;
use host::{Clip, Host, Mods};
use std::sync::Arc;

/// Remember a sum, then copy its answer or go on with it.
pub fn keep(a: &mut App, host: &mut dyn Host, asked: String, copy: String, on: bool) {
    a.keep_sum(&asked, &copy);
    if on {
        a.show_text(Mode::Maths, &copy);
    } else {
        run(a, Act::Copy(Clip::Text(copy)), host);
    }
}

/// Out of the earlier sums.
pub fn forget(a: &mut App, s: String) {
    a.features.maths.sums.retain(|x| x.0 != s);
    a.features.save();
    a.rebuild(true);
}

/// The graph as a picture, to paste.
pub fn copy_graph(a: &mut App, host: &mut dyn Host, q: String) {
    let plot = a.features.maths.plot.clone().filter(|p| p.text == q).or_else(|| Plot::of(&q, drawing::SHAPE));
    if let Some(p) = plot {
        let png = graph::picture(&mut a.kit, &p);
        run(a, Act::Copy(Clip::Image(Arc::new(png), "image/png".into())), host);
    }
}

/// Ctrl+G: what is typed in maths is drawn, or worked out again.
pub fn chord(a: &mut App, letter: char, mods: Mods) -> bool {
    if letter != 'g' || mods.shift || !a.has(Mode::Maths) {
        return false;
    }
    if a.mode == Mode::Maths {
        a.set_tab(if a.graphing() { 0 } else { 1 });
    } else {
        a.enter(Mode::Graph);
    }
    true
}
