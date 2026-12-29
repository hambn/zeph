//! The two pictures a surface switches between, and drawing on them.

use super::{Buffer, Client, Is};
use host::{Event, Frame, Part};
use sys::Map;
use std::os::fd::AsRawFd;

impl Client {
    /// The picture that can be drawn on now, if the desktop wants one.
    pub(super) fn free_buffer(&self) -> Option<usize> {
        let p = self.panel.as_ref().filter(|p| p.configured && !p.waiting)?;
        p.buffers.iter().position(|b| !b.busy)
    }

    /// Paint picture `i` and put it on screen.
    pub(super) fn fill(&mut self, i: usize, paint: &mut dyn FnMut(Frame) -> Vec<Part>) {
        let cb = self.new(Is::FrameCallback);
        let p = self.panel.as_mut().unwrap();
        let (w, h) = p.pixels;
        let b = &mut p.buffers[i];
        let kept = std::mem::replace(&mut b.painted, true);
        let parts = paint(Frame { px: b.map.pixels(), w, h, scale: p.scale, which: i, kept });
        // The first one shows all there is.
        let parts = if std::mem::replace(&mut p.fresh, false) { vec![[0, 0, w as i32, h as i32]] } else { parts };
        b.busy = true;
        p.waiting = true;
        let (surface, id) = (p.surface, b.id);
        self.w.req(surface, 1).u(id).i(0).i(0);
        for [x0, y0, x1, y1] in parts {
            self.w.req(surface, 9).i(x0).i(y0).i(x1 - x0).i(y1 - y0);
        }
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
            made.push(Buffer { id, map, busy: false, painted: false });
        }
        let p = self.panel.as_mut().unwrap();
        p.buffers = made;
        p.pixels = (w, h);
        p.waiting = false;
        p.fresh = true;
    }
}
