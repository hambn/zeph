//! The pictures of open windows.

use crate::{desk, prefs};
use crate::launcher::App;
use crate::work::{Done, Lane};

#[derive(Default)]
pub struct State {
    /// The windows that are open.
    pub open: Vec<host::Window>,
    /// Windows whose pictures were taken since the launcher opened.
    pub taken: Vec<String>,
}

impl App {
    /// Take a window's picture, once for each time the launcher opens.
    pub fn take_preview(&mut self, id: &str) {
        if self.tools.windows.taken.iter().any(|t| t == id) || !prefs::on(&self.world.set, "windows.pictures") {
            return;
        }
        self.tools.windows.taken.push(id.into());
        let (id, k) = (id.to_string(), self.scale);
        self.kit.work.run(Lane::Look, move || {
            let (w, h, px) = desk::system().preview(&id)?;
            let mut p = paint::picture::Picture::new(w, h);
            p.px = px;
            let p = p.fitted((398.0 * k) as usize, (230.0 * k) as usize, false);
            Some(Box::new(move |a: &mut App| a.kit.pics.keep(&format!("window:{id}"), p)) as Done)
        });
    }
}
