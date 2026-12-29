//! The colours lately picked.

use crate::launcher::App;

#[derive(Default)]
pub struct State {
    pub colors: Vec<u32>,
    pub second: Option<u32>,
}

impl App {
    pub fn keep_color(&mut self, c: u32) {
        let colors = &mut self.features.colours.colors;
        colors.retain(|x| *x != c);
        colors.insert(0, c);
        colors.truncate(60);
        self.features.save();
    }
}
