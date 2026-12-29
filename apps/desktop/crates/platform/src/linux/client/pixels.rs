//! The two pictures a surface switches between, and drawing on them.

use super::{Buffer, Client, Is};
use host::{Event, Frame};
use sys::Map;
use std::os::fd::AsRawFd;

impl Client {
    /// The picture that can be drawn on now, if the desktop wants one.
    pub(super) fn free_buffer(&self) -> Option<usize> {
        let p = self.panel.as_ref().filter(|p| p.configured && !p.waiting)?;
        p.buffers.iter().position(|b| !b.busy)
    }

    /// Paint picture `i` and put it on screen.
    pub(super) fn fill(&mut self, i: usize, paint: &mut dyn FnMut(Frame)) {
        let cb = self.new(Is::FrameCallback);
        let p = self.panel.as_mut().unwrap();
        let (w, h) = p.pixels;
        paint(Frame { px: p.buffers[i].map.pixels(), w, h, scale: p.scale });
        // Tell the compositor only about the rows that differ.
        let rows = if p.last < 2 && p.last != i { changed(&mut p.buffers, w, h) } else { (0, h) };
        let across = if rows.1 == 0 { 0 } else { w };
        let b = &mut p.buffers[i];
        b.busy = true;
        p.last = i;
        p.waiting = true;
        let (surface, id) = (p.surface, b.id);
        self.w.req(surface, 1).u(id).i(0).i(0);
        self.w.req(surface, 9).i(0).i(rows.0 as i32).i(across as i32).i(rows.1 as i32);
        self.w.req(surface, 3).u(cb);
        self.w.req(surface, 6);
        for b in std::mem::take(&mut self.former) {
            self.destroy(b, 0);
        }
        let _ = self.w.flush();
    }

    pub(super) fn rescale(&mut self, s: f32) {
        let Some(p) = &mut self.panel else { return };
        if (p.scale - s).abs() < 0.001 || s <= 0.0 {
            return;
        }
        p.scale = s;
        self.make_buffers();
        if self.panel.as_ref().is_some_and(|p| p.configured) {
            self.out.push(Event::Ready);
        }
    }

    pub(super) fn drop_buffers(&mut self) {
        let Some(p) = &mut self.panel else { return };
        let old = std::mem::take(&mut p.buffers);
        let pool = std::mem::take(&mut p.pool);
        for b in old {
            self.destroy(b.id, 0);
        }
        self.destroy(pool, 1);
    }

    pub(super) fn make_buffers(&mut self) {
        self.drop_buffers();
        let Some(p) = &self.panel else { return };
        let (w, h) = ((p.size.0 as f32 * p.scale).round() as usize, (p.size.1 as f32 * p.scale).round() as usize);
        let len = w * h * 4;
        let mut made = Vec::new();
        for i in 0..2 {
            let Ok(fd) = sys::shared_memory(len) else { return };
            let Ok(map) = Map::fd(fd.as_raw_fd(), len, true) else { return };
            let (shm, pool, id) = (self.g.shm, self.new(Is::Dead), self.new(Is::Buffer(i)));
            self.w.req(shm, 0).u(pool).fd(fd).i(len as i32);
            self.w.req(pool, 0).u(id).i(0).i(w as i32).i(h as i32).i(w as i32 * 4).u(0);
            self.destroy(pool, 1);
            made.push(Buffer { id, map, busy: false });
        }
        let p = self.panel.as_mut().unwrap();
        p.buffers = made;
        p.pixels = (w, h);
        p.waiting = false;
        p.last = 9;
    }
}

/// The first row where the two pictures differ, and how many there are up to
/// the last.
fn changed(both: &mut [Buffer], w: usize, h: usize) -> (usize, usize) {
    let (a, b) = both.split_at_mut(1);
    let (x, y) = (a[0].map.pixels(), b[0].map.pixels());
    let differs = |r: &usize| x[r * w..r * w + w] != y[r * w..r * w + w];
    let Some(top) = (0..h).find(differs) else { return (0, 0) };
    let last = (top..h).rev().find(differs).unwrap_or(top);
    (top, last + 1 - top)
}
