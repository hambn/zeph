//! What a key or a click does.

use super::drawing;
use super::graph::{self, Plot};
use crate::item::{Act, Mode};
use crate::launcher::App;
use crate::launcher::act;
use host::{Clip, Host, Mods};
use std::sync::Arc;

/// What only maths does.
#[derive(Clone, Debug)]
pub enum MathsAct {
    /// Keep a sum among the earlier ones and copy its result, or go on with it.
    Keep(String, String, bool),
    Forget(String),
    /// In, out, or with 0 back to where it started.
    Zoom(i32),
    CopyGraph(String),
}

pub fn run(a: &mut App, act: MathsAct, host: &mut dyn Host) {
    match act {
        MathsAct::Keep(asked, copy, on) => keep(a, host, asked, copy, on),
        MathsAct::Forget(s) => forget(a, s),
        MathsAct::Zoom(way) => drawing::zoom(a, way),
        MathsAct::CopyGraph(q) => copy_graph(a, host, q),
    }
}

/// Remember a sum, then copy its answer or go on with it.
fn keep(a: &mut App, host: &mut dyn Host, asked: String, copy: String, on: bool) {
    a.keep_sum(&asked, &copy);
    if on {
        a.show_text(Mode::Maths, &copy);
    } else {
        act::run(a, Act::Copy(Clip::Text(copy)), host);
    }
}

/// Out of the earlier sums.
fn forget(a: &mut App, s: String) {
    a.features.maths.sums.retain(|x| x.0 != s);
    a.features.save();
    a.rebuild(true);
}

/// The graph as a picture, to paste.
fn copy_graph(a: &mut App, host: &mut dyn Host, q: String) {
    let plot = a.features.maths.plot.clone().filter(|p| p.text == q).or_else(|| Plot::of(&q, drawing::SHAPE));
    if let Some(p) = plot {
        let png = graph::picture(&mut a.kit, &p);
        act::run(a, Act::Copy(Clip::Image(Arc::new(png), "image/png".into())), host);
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
