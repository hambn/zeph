//! The surface: bringing it up, its size, and what of it is glass.

use super::{Catcher, Client, Is, Panel};
use host::{Event, Place, Shape};

impl Client {
    /// Bring up the surface: a panel above everything, or a window like any
    /// other where that is wanted or all there is.
    pub(super) fn open(&mut self, size: (u32, u32), glass: Shape, place: Place, token: Option<&str>) {
        let layered = self.layered && self.window.is_none();
        if layered {
            self.catch_clicks();
        }
        let (compositor, surface) = (self.g.compositor, self.new(Is::Surface));
        self.w.req(compositor, 0).u(surface);
        let (role, top, margin) = if layered { (self.as_panel(surface, size, glass, place), 0, [0; 4]) } else { self.as_window(surface, size) };
        if let Some(t) = token.filter(|_| !layered) {
            self.activate(surface, t);
        }
        let (viewport, fractional) = self.follow_scale(surface, size);
        let effect = self.blur_behind(surface);
        self.w.req(surface, 6);
        self.panel = Some(Panel {
            surface,
            role,
            top,
            base: self.g.xdg,
            viewport,
            fractional,
            effect,
            size,
            scale: 1.0,
            pixels: (0, 0),
            pool: 0,
            buffers: Vec::new(),
            fresh: true,
            configured: false,
            waiting: false,
            focused: false,
            glass: Vec::new(),
            margin,
            floating: (size.0 - margin[0] - margin[2], size.1 - margin[1] - margin[3]),
            asked: None,
            coming: None,
            state: (false, false),
        });
        self.make_buffers();
        let _ = self.w.flush();
    }

    fn as_panel(&mut self, surface: u32, (w, h): (u32, u32), glass: Shape, place: Place) -> u32 {
        let (layers, role) = (self.g.layers, self.new(Is::LayerSurface));
        self.w.req(layers, 0).u(role).u(surface).u(0).u(3).s("zeph");
        self.w.req(role, 0).u(w).u(h);
        // Without an edge to hold on to it stands in the middle. The room
        // around the glass is the same on both sides, so the glass does too.
        let edge = (place.y > 0 && place.y < 2) as u32 * 2 | (place.y < 0 || place.y == 2) as u32 | (place.x < 0) as u32 * 4 | (place.x > 0) as u32 * 8;
        self.w.req(role, 1).u(edge);
        self.w.req(role, 2).i(-1);
        let across = place.gap - glass.x;
        let down = if place.y == 2 {
            // High enough that the eye finds it, with room below to grow.
            let o = self.outputs.iter().find(|o| o.id == self.last_output).or(self.outputs.first());
            let height = o.map_or(1080.0, |o| o.height / o.scale);
            (height * 0.18).min(height - glass.h - 40.0).max(0.0) - glass.y
        } else {
            place.gap - glass.y
        };
        self.w.req(role, 3).i(down as i32).i(across as i32).i(down as i32).i(across as i32);
        self.w.req(role, 4).u(1);
        role
    }

    /// The role, the window itself, and the room for a shadow around it.
    fn as_window(&mut self, surface: u32, (w, h): (u32, u32)) -> (u32, u32, [u32; 4]) {
        let (title, app) = self.window.unwrap_or(("Zeph", "zeph"));
        let (xdg, role, top) = (self.g.xdg, self.new(Is::XdgSurface), self.new(Is::Toplevel));
        self.w.req(xdg, 2).u(role).u(surface);
        self.w.req(role, 1).u(top);
        self.w.req(top, 2).s(title);
        self.w.req(top, 3).s(app);
        let Some(s) = &self.sizing else {
            // One size only, and no window geometry: KWin would move the
            // blur by it.
            self.w.req(top, 7).i(w as i32).i(h as i32);
            self.w.req(top, 8).i(w as i32).i(h as i32);
            return (role, top, [0; 4]);
        };
        let margin = s.margin;
        let (iw, ih) = (w - margin[0] - margin[2], h - margin[1] - margin[3]);
        self.w.req(top, 8).i(s.min.0.min(iw) as i32).i(s.min.1.min(ih) as i32);
        // What shows is the window, not the shadow around it.
        self.w.req(role, 3).i(margin[0] as i32).i(margin[1] as i32).i(iw as i32).i(ih as i32);
        (role, top, margin)
    }

    /// Hear of scales between whole ones, where the desktop has them.
    fn follow_scale(&mut self, surface: u32, (w, h): (u32, u32)) -> (u32, u32) {
        let (scales, viewports) = (self.g.fractional, self.g.viewporter);
        if scales == 0 || viewports == 0 {
            return (0, 0);
        }
        let viewport = self.new(Is::Dead);
        self.w.req(viewports, 1).u(viewport).u(surface);
        self.w.req(viewport, 2).i(w as i32).i(h as i32);
        let fractional = self.new(Is::Scale);
        self.w.req(scales, 1).u(fractional).u(surface);
        (viewport, fractional)
    }

    fn blur_behind(&mut self, surface: u32) -> u32 {
        let (new, old) = (self.g.blur, self.g.old_blur);
        if self.no_blur || new == 0 && old == 0 {
            return 0;
        }
        let effect = self.new(Is::Dead);
        let (from, op) = if new != 0 { (new, 1) } else { (old, 0) };
        self.w.req(from, op).u(effect).u(surface);
        effect
    }

    pub(super) fn close(&mut self) {
        self.drop_buffers();
        let Some(p) = self.panel.take() else { return };
        self.held = None;
        self.dead = None;
        self.destroy(p.effect, if self.g.blur != 0 { 0 } else { 2 });
        self.destroy(p.fractional, 0);
        self.destroy(p.viewport, 0);
        self.destroy(p.top, 0);
        self.destroy(p.role, if p.top != 0 { 0 } else { 7 });
        self.destroy(p.surface, 0);
        for c in std::mem::take(&mut self.catchers) {
            self.destroy(c.viewport, 0);
            self.destroy(c.role, 7);
            self.destroy(c.surface, 0);
            self.destroy(c.buffer, 0);
        }
        let _ = self.w.flush();
    }

    /// A clear surface on every screen, to notice a click beside the panel.
    fn catch_clicks(&mut self) {
        if self.g.pixel == 0 || self.g.viewporter == 0 {
            return;
        }
        for (i, output) in self.outputs.iter().map(|o| o.id).collect::<Vec<_>>().into_iter().enumerate() {
            let (c, l, px, vp) = (self.g.compositor, self.g.layers, self.g.pixel, self.g.viewporter);
            let surface = self.new(Is::Dead);
            let role = self.new(Is::Catcher(i));
            let buffer = self.new(Is::Dead);
            let viewport = self.new(Is::Dead);
            self.w.req(c, 0).u(surface);
            self.w.req(l, 0).u(role).u(surface).u(output).u(3).s("zeph-outside");
            self.w.req(px, 1).u(buffer).u(0).u(0).u(0).u(0);
            self.w.req(vp, 1).u(viewport).u(surface);
            self.w.req(role, 0).u(0).u(0);
            self.w.req(role, 1).u(15);
            self.w.req(role, 2).i(-1);
            self.w.req(surface, 6);
            self.catchers.push(Catcher { surface, role, viewport, buffer });
        }
    }

    /// Take on the size the desktop asked for.
    pub(super) fn resize(&mut self) {
        let Some(sizing) = &self.sizing else { return };
        let margin = sizing.margin;
        let Some(p) = &mut self.panel else { return };
        let Some((w, h, full, maximized)) = p.asked.take() else { return };
        // Without a size of its own, it goes back to what it last had.
        let inner = (if w > 0 { w } else { p.floating.0 }, if h > 0 { h } else { p.floating.1 });
        let margin = if full { [0; 4] } else { margin };
        if !full {
            p.floating = inner;
        }
        let size = (inner.0 + margin[0] + margin[2], inner.1 + margin[1] + margin[3]);
        if size == p.size && margin == p.margin && p.state == (full, maximized) {
            return;
        }
        let changed = size != p.size;
        (p.size, p.margin, p.state) = (size, margin, (full, maximized));
        p.glass.clear();
        let (role, viewport) = (p.role, p.viewport);
        self.w.req(role, 3).i(margin[0] as i32).i(margin[1] as i32).i(inner.0 as i32).i(inner.1 as i32);
        if changed {
            if viewport != 0 {
                self.w.req(viewport, 2).i(size.0 as i32).i(size.1 as i32);
            }
            self.make_buffers();
        }
        self.out.push(Event::Resized { w: inner.0, h: inner.1, full, maximized });
    }

    /// Say where the glass is: what is blurred and what can be clicked.
    pub(super) fn place(&mut self, glass: &[Shape]) {
        let Some(p) = &mut self.panel else { return };
        if p.glass == glass {
            return;
        }
        p.glass = glass.to_vec();
        // Blur stops short of a rounded edge; a window that fills has none.
        let inset = if p.state.0 { 0.0 } else { 0.5 };
        let (surface, effect) = (p.surface, p.effect);
        let shift = if self.shifts_blur { (p.margin[0] as f32, p.margin[1] as f32) } else { (0.0, 0.0) };
        // A window that can be resized is also taken hold of a little outside
        // its edges, in the room its shadow has.
        let grab = match &self.sizing {
            Some(s) if p.top != 0 && !p.state.0 => s.grab as f32,
            _ => 0.0,
        };
        let r = if grab > 0.0 {
            let held: Vec<Shape> = glass.iter().map(|g| Shape { x: g.x - grab, y: g.y - grab, w: g.w + 2.0 * grab, h: g.h + 2.0 * grab, radius: 0.0 }).collect();
            self.region(&held, 0.0, (0.0, 0.0))
        } else {
            self.region(glass, 0.0, (0.0, 0.0))
        };
        self.w.req(surface, 5).u(r);
        if effect != 0 {
            let b = self.region(glass, inset, shift);
            self.w.req(effect, 1).u(b);
            if self.g.blur == 0 {
                self.w.req(effect, 0);
            }
            self.destroy(b, 0);
        }
        self.destroy(r, 0);
    }

    /// Regions are whole rectangles, so a rounded one is a stack of rows.
    fn region(&mut self, glass: &[Shape], shrink: f32, shift: (f32, f32)) -> u32 {
        let id = self.new(Is::Dead);
        let c = self.g.compositor;
        self.w.req(c, 1).u(id);
        for s in glass {
            let (x, y, w, h) = (s.x + shrink - shift.0, s.y + shrink - shift.1, s.w - shrink * 2.0, s.h - shrink * 2.0);
            let r = (s.radius - shrink).clamp(0.0, w.min(h) / 2.0);
            let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| {
                let (x0, y0, x1, y1) = (x0.round() as i32, y0.round() as i32, x1.round() as i32, y1.round() as i32);
                if x1 > x0 && y1 > y0 {
                    self.w.req(id, 1).i(x0).i(y0).i(x1 - x0).i(y1 - y0);
                }
            };
            let rows = r.ceil() as i32;
            for i in 0..rows {
                let d = r - i as f32 - 0.5;
                let inset = r - (r * r - d * d).max(0.0).sqrt();
                add(x + inset, y + i as f32, x + w - inset, y + i as f32 + 1.0);
                add(x + inset, y + h - i as f32 - 1.0, x + w - inset, y + h - i as f32);
            }
            add(x, y + rows as f32, x + w, y + h - rows as f32);
        }
        id
    }
}
