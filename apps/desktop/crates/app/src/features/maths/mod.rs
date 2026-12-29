//! Calculating, solving and drawing.

pub mod acts;
pub mod drawing;
pub mod graph;
pub mod help;
pub mod list;
pub mod panel;
mod state;
pub use state::State;

use crate::features::{self, Feature};
use crate::help::Page;
use crate::help::demo::Scene;
use crate::item::{About, Art, Details, Mode, Row};
use crate::launcher::{App, Hit};
use crate::launcher::rows::List;
use crate::load::Heap;
use crate::prefs::{Pref, prefs};
use crate::prefs::Kind::*;
use crate::ui::glyphs::Glyph;
use engine::maths::Answer;
use graph::Plot;
use host::{Host, Key, Mods};
use paint::canvas::{Canvas, Color};

pub const ABOUT: About = About {
    mode: Mode::Maths,
    name: "Maths",
    words: "calculator calculate math solve equation graph plot function curve chart statistics matrix",
    glyph: Glyph::Sigma,
    color: Color::rgb(0xb388ff),
    key: 'm',
    hint: "Calculate, solve or draw anything",
    what: "Calculate, solve, and draw graphs",
};

#[rustfmt::skip]
const PREFS: &[Pref] = prefs! {
    "maths.words" "Keywords" "Typed before a space on the first page" Text("m, maths, g, graph"), "m, math, maths, calc, calculate, g, graph, plot";
    "maths.home" "In every search" "Answers on the first page as you type" Switch, "yes";
};

pub struct Maths;
impl Feature for Maths {
    fn about(&self) -> &'static About {
        &ABOUT
    }

    fn prefs(&self) -> &'static [Pref] {
        PREFS
    }

    fn page(&self) -> &'static Page {
        &help::PAGE
    }

    fn scenes(&self) -> &'static [Scene] {
        help::SCENES
    }

    fn tabs(&self, a: &App) -> Vec<String> {
        list::tabs(a)
    }

    fn rows(&self, a: &App, q: &str) -> List {
        list::rows(a, q)
    }

    fn answer(&self, a: &App, text: &str, out: &mut Vec<Row>) {
        list::answer(a, text, out);
    }

    fn opens(&self) -> Option<char> {
        Some('=')
    }

    fn read(&self, s: &mut features::State, line: &[&str]) {
        match line {
            ["ans", v] => s.maths.ans = v.parse().unwrap_or(0.0),
            ["sum", asked, r] => s.maths.sums.push((asked.to_string(), r.to_string())),
            _ => {}
        }
    }

    fn write(&self, s: &features::State, out: &mut String) {
        let flat = |t: &str| t.replace(['\t', '\n'], " ");
        *out += &format!("ans\t{}\n", s.maths.ans);
        s.maths.sums.iter().for_each(|(a, r)| *out += &format!("sum\t{}\t{}\n", flat(a), flat(r)));
    }

    fn bytes(&self, a: &App) -> usize {
        let m = &a.features.maths;
        m.sums.heap() + [&m.plot, &m.small].into_iter().flatten().map(|p| p.bytes()).sum::<usize>()
    }

    fn typed(&self, a: &mut App, text: &str) {
        // The other sides of maths only hold examples.
        if a.mode == Mode::Maths && a.tab > 1 && !text.is_empty() {
            a.tab = 0;
        }
        if a.graphing() {
            drawing::typed(a, text);
        }
    }

    fn draw(&self, a: &mut App, c: &mut Canvas) -> bool {
        drawing::draw(a, c)
    }

    fn chord(&self, a: &mut App, letter: char, mods: Mods) -> bool {
        acts::chord(a, letter, mods)
    }

    fn key(&self, a: &mut App, key: Key, letter: char, mods: Mods, host: &mut dyn Host) -> bool {
        drawing::key(a, key, letter, mods, host)
    }

    fn wheel(&self, a: &mut App, at: (f32, f32), dy: f32, smooth: bool) -> bool {
        drawing::wheel(a, at.0, at.1, dy, smooth)
    }

    fn dragged(&self, a: &mut App, held: &Hit, from: (f32, f32), to: (f32, f32)) {
        if *held == Hit::Plot {
            drawing::drag(a, to.0 - from.0, to.1 - from.1);
        }
    }

    fn forget(&self, a: &mut App) {
        a.features.maths.plot = None;
        a.features.maths.small = None;
    }

    fn empty(&self, a: &App, typed: bool) -> Option<&'static str> {
        if !typed {
            return None;
        }
        Some(if a.graphing() { "Keep typing: this is not a function yet" } else { "Keep typing: there is no answer to this yet" })
    }

    fn preview(&self, a: &mut App, mode: Mode, text: &str, d: &mut Details) -> Option<Answer> {
        if mode != Mode::Graph {
            return engine::maths::answer(text, a.features.maths.ans);
        }
        a.features.maths.small = Plot::of(text, 0.62);
        d.art = Art::Graph(text.to_string());
        None
    }
}
