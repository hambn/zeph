//! Files dragged from the panel to another program.
//!
//! The panel floats above everything, and so stands in the way of what they
//! are meant for. It can't be closed, as that would end the drag, so it turns
//! clear and lets everything through once the pointer has left it.

use super::{Buffer, Client, Is};
use crate::linux::wire::Args;
use host::{Clip, Event, Shape, Sticker};
use std::sync::Arc;

pub(super) struct Drag {
    source: u32,
    files: Arc<Clip>,
    /// What goes along with the pointer.
    icon: u32,
    viewport: u32,
    buffer: Option<Buffer>,
    /// The panel can't be seen any more.
    pub aside: bool,
    /// What is under the pointer takes one of the kinds offered, and knows
    /// what to do with it.
    taken: (bool, bool),
    /// They were let go over something that wanted them.
    dropped: bool,
}

impl Client {
    pub(super) fn start_drag(&mut self, files: &[String], picture: Sticker) -> bool {
        // Before the third version nobody says when it is over.
        if self.g.data_manager == 0 || self.g.data_manager_version < 3 || self.g.seat == 0 || self.press_serial == 0 {
            return false;
        }
        let Some((surface, scale)) = self.panel.as_ref().map(|p| (p.surface, p.scale)) else { return false };
        self.end_drag();
        let (manager, seat) = (self.g.data_manager, self.g.seat);
        if self.plain_device == 0 && self.dragger == 0 {
            self.dragger = self.new(Is::Dragger);
            let d = self.dragger;
            self.w.req(manager, 1).u(d).u(seat);
        }
        let device = if self.plain_device != 0 { self.plain_device } else { self.dragger };
        let source = self.new(Is::DragSource);
        self.w.req(manager, 0).u(source);
        for t in ["text/uri-list", "text/plain;charset=utf-8", "text/plain"] {
            self.w.req(source, 0).s(t);
        }
        // Copied or moved, as whoever takes them likes.
        self.w.req(source, 2).u(3);
        let (compositor, icon) = (self.g.compositor, self.new(Is::Dead));
        self.w.req(compositor, 0).u(icon);
        let serial = self.press_serial;
        self.w.req(device, 0).u(source).u(surface).u(icon).u(serial);

        let mut viewport = 0;
        let mut buffer = self.shared(picture.w, picture.h);
        if let Some(b) = &mut buffer {
            b.map.pixels().copy_from_slice(&picture.px);
            if self.g.viewporter != 0 {
                viewport = self.new(Is::Dead);
                let m = self.g.viewporter;
                let of = |n: usize| ((n as f32 / scale).round() as i32).max(1);
                self.w.req(m, 1).u(viewport).u(icon);
                self.w.req(viewport, 2).i(of(picture.w)).i(of(picture.h));
            }
            self.w.req(icon, 1).u(b.id).i(0).i(0);
            self.w.req(icon, 9).i(0).i(0).i(picture.w as i32).i(picture.h as i32);
            self.w.req(icon, 6);
        }
        self.drag = Some(Drag { source, files: Arc::new(Clip::Files(files.to_vec())), icon, viewport, buffer, aside: false, taken: (false, false), dropped: false });
        let _ = self.w.flush();
        true
    }

    /// Where the files are at the moment. Nothing is taken here.
    pub(super) fn dragged_over(&mut self, op: u16, a: &mut Args) {
        let ours = self.panel.as_ref().map_or(0, |p| p.surface);
        match op {
            1 => {
                a.u();
                if a.u() != ours {
                    self.step_aside();
                }
            }
            2 => self.step_aside(),
            _ => {}
        }
    }

    pub(super) fn dragger_event(&mut self, op: u16, mut a: Args) {
        if op == 0 {
            let o = a.u();
            self.is.insert(o, Is::Dead);
            self.unwanted.push(o);
            return;
        }
        self.dragged_over(op, &mut a);
        // What is offered here is ours, or the clipboard, which is read
        // another way.
        if op == 2 || op == 5 {
            for o in std::mem::take(&mut self.unwanted) {
                self.destroy(o, 2);
            }
        }
    }

    pub(super) fn drag_event(&mut self, id: u32, op: u16, mut a: Args) {
        let Some(d) = self.drag.as_mut().filter(|d| d.source == id) else {
            if op == 1 {
                self.w.fds.pop_front();
            }
            return;
        };
        match op {
            0 => d.taken.0 = !a.s().is_empty(),
            5 => d.taken.1 = a.u() != 0,
            1 => {
                let (mime, files) = (a.s(), d.files.clone());
                if let Some(fd) = self.w.fds.pop_front() {
                    super::clipboard::give(files, mime, fd);
                }
            }
            2 => {
                let dropped = d.dropped;
                self.end_drag();
                if !dropped {
                    self.out.push(Event::Dragged(false));
                }
            }
            // Also said where nobody wanted them, right before it is called off.
            3 if d.taken == (true, true) => {
                // They may still be read, so the source stays until the end.
                d.dropped = true;
                self.out.push(Event::Dragged(true));
            }
            4 => self.end_drag(),
            _ => {}
        }
    }

    fn step_aside(&mut self) {
        let Some(d) = self.drag.as_mut().filter(|d| !d.aside && !d.dropped) else { return };
        d.aside = true;
        // Without any region at all, all of the window would be blurred.
        self.place(&[Shape { x: 0.0, y: 0.0, w: 2.0, h: 2.0, radius: 0.0 }]);
        let Some(p) = &mut self.panel else { return };
        let (surface, (w, h)) = (p.surface, p.pixels);
        if let Some(b) = &mut p.buffer {
            b.map.pixels().fill(0);
            b.painted = false;
            p.fresh = true;
            self.w.req(surface, 1).u(b.id).i(0).i(0);
            self.w.req(surface, 9).i(0).i(0).i(w as i32).i(h as i32);
        }
        self.w.req(surface, 6);
        self.catch(false);
        let _ = self.w.flush();
    }

    /// Whether clicks beside the panel are noticed, or go to what is there.
    fn catch(&mut self, on: bool) {
        let nothing = if on { 0 } else { self.region(&[], 0.0, (0.0, 0.0)) };
        for s in self.catchers.iter().map(|c| c.surface).collect::<Vec<_>>() {
            self.w.req(s, 5).u(nothing);
            self.w.req(s, 6);
        }
        self.destroy(nothing, 0);
    }

    pub(super) fn end_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        self.destroy(d.source, 1);
        self.destroy(d.viewport, 0);
        self.destroy(d.icon, 0);
        if let Some(b) = d.buffer {
            self.destroy(b.id, 0);
        }
        if d.aside && !d.dropped && self.panel.is_some() {
            self.catch(true);
            self.out.push(Event::Ready);
        }
        let _ = self.w.flush();
    }
}
