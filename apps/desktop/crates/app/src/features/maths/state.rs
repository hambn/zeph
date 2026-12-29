//! The sums that were kept, and what is drawn.

use super::graph::Plot;
use crate::item::Mode;
use crate::launcher::App;

#[derive(Default)]
pub struct State {
    /// What "ans" stands for, and the sums kept, newest first.
    pub ans: f64,
    pub sums: Vec<(String, String)>,
    pub plot: Option<Plot>,
    /// The one drawn small, beside a list.
    pub small: Option<Plot>,
}

impl App {
    pub fn keep_sum(&mut self, asked: &str, copy: &str) {
        let maths = &mut self.features.maths;
        maths.sums.retain(|s| s.0 != asked);
        maths.sums.insert(0, (asked.into(), copy.into()));
        maths.sums.truncate(80);
        if let Ok(v) = copy.replace(',', "").parse() {
            maths.ans = v;
        }
        self.features.save();
    }

    /// Maths, turned to the drawing.
    pub fn graphing(&self) -> bool {
        self.mode == Mode::Maths && self.tab == 1
    }
}
