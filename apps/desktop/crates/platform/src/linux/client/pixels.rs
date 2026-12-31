//! The picture a surface shows, and drawing on it.
//!
//! There is only one. The desktop takes over the parts that changed when it
//! shows a frame, and only then asks for the next, so nobody looks at the
//! pixels while they are painted. A second picture would double what a window
//! needs, and every change would have to be painted on both.

use super::{Buffer, Client, Is};
use host::{Event, Frame, Part};
use sys::Map;
use std::os::fd::AsRawFd;

impl Client {
    /// Paint the picture and put it on screen.
    pub(super) fn fill(&mut self, paint: &mut dyn FnMut(Frame) -> Vec<Part>) {
        let cb = self.new(Is::FrameCallback);
        let p = self.panel.as_mut().unwrap();
        let (w, h) = p.pixels;
        let Some(b) = &mut p.buffer else { return };
        let kept = std::mem::replace(&mut b.painted, true);
        let parts = paint(Frame { px: b.map.pixels(), w, h, scale: p.scale, kept });
        // The first one shows all there is.
        let parts = if std::mem::replace(&mut p.fresh, false) { vec![[0, 0, w as i32, h as i32]] } else { parts };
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
        self.make_buffer();
        if self.panel.as_ref().is_some_and(|p| p.configured) {
            self.out.push(Event::Ready);
        }
    }

    pub(super) fn drop_buffer(&mut self) {
        if let Some(b) = self.panel.as_mut().and_then(|p| p.buffer.take()) {
            self.destroy(b.id, 0);
        }
    }

    pub(super) fn make_buffer(&mut self) {
        self.drop_buffer();
        let Some(p) = &mut self.panel else { return };
        let (w, h) = ((p.size.0 as f32 * p.scale).round() as usize, (p.size.1 as f32 * p.scale).round() as usize);
        (p.pixels, p.waiting, p.fresh) = ((w, h), false, true);
        let b = self.shared(w, h);
        if let Some(p) = &mut self.panel {
            p.buffer = b;
        }
    }

    /// Pixels that the desktop can read too.
    pub(super) fn shared(&mut self, w: usize, h: usize) -> Option<Buffer> {
        let len = w * h * 4;
        let fd = sys::shared_memory(len).ok()?;
        let map = Map::fd(fd.as_raw_fd(), len, true).ok()?;
        let (shm, pool, id) = (self.g.shm, self.new(Is::Dead), self.new(Is::Dead));
        self.w.req(shm, 0).u(pool).fd(fd).i(len as i32);
        self.w.req(pool, 0).u(id).i(0).i(w as i32).i(h as i32).i(w as i32 * 4).u(0);
        self.destroy(pool, 1);
        Some(Buffer { id, map, painted: false })
    }
}
