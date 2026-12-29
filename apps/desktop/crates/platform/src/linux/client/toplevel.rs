//! What only a window like any other has: a title, edges to pull, a menu.

use super::{Client, Is, Output};

impl Client {
    fn toplevel(&self) -> Option<u32> {
        self.panel.as_ref().map(|p| p.top).filter(|t| *t != 0)
    }

    /// Let the pointer that is pressed carry the window along.
    pub fn carry(&mut self) {
        let Some(top) = self.toplevel() else { return };
        let (seat, serial) = (self.g.seat, self.serial);
        self.w.req(top, 5).u(seat).u(serial);
        let _ = self.w.flush();
    }

    /// Have every key come here, also those that are shortcuts of the desktop.
    pub fn all_keys(&mut self, on: bool) {
        if on == (self.inhibitor != 0) || self.g.inhibit == 0 {
            return;
        }
        if on {
            let Some(surface) = self.panel.as_ref().map(|p| p.surface) else { return };
            self.inhibitor = self.new(Is::Dead);
            let (m, i, seat) = (self.g.inhibit, self.inhibitor, self.g.seat);
            self.w.req(m, 1).u(i).u(surface).u(seat);
        } else {
            let i = std::mem::take(&mut self.inhibitor);
            self.destroy(i, 0);
        }
        let _ = self.w.flush();
    }

    /// The menu the desktop has for a window, at a place in it.
    pub fn window_menu(&mut self, x: i32, y: i32) {
        let Some(top) = self.toplevel() else { return };
        let (seat, serial) = (self.g.seat, self.serial);
        self.w.req(top, 4).u(seat).u(serial).i(x).i(y);
        let _ = self.w.flush();
    }

    pub fn set_title(&mut self, title: &str) {
        let Some(top) = self.toplevel() else { return };
        self.w.req(top, 2).s(title);
        let _ = self.w.flush();
    }

    /// The largest screen there is, in the sizes windows are given.
    pub fn screen(&self) -> Option<(u32, u32)> {
        let of = |v: fn(&Output) -> f32| self.outputs.iter().map(|o| (v(o) / o.scale) as u32).max().filter(|v| *v > 0);
        of(|o| o.width).zip(of(|o| o.height))
    }

    pub fn minimize(&mut self) {
        let Some(top) = self.toplevel() else { return };
        self.w.req(top, 13);
        let _ = self.w.flush();
    }

    pub fn maximize(&mut self, on: bool) {
        let Some(top) = self.toplevel() else { return };
        self.w.req(top, if on { 9 } else { 10 });
        let _ = self.w.flush();
    }

    /// Let the pointer that is pressed pull an edge or a corner: 1 is the top,
    /// 2 the bottom, 4 the left, 8 the right, and a corner is two of them.
    pub fn stretch(&mut self, edges: u32) {
        let Some(top) = self.toplevel() else { return };
        let (seat, serial) = (self.g.seat, self.serial);
        self.w.req(top, 6).u(seat).u(serial).u(edges);
        let _ = self.w.flush();
    }
}
