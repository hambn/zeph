//! What the compositor offers and says, sent on to where it belongs.

use super::{Client, Is, Output};
use crate::linux::wire::Args;
use host::Event;

impl Client {
    fn bind(&mut self, name: u32, iface: &str, version: u32, is: Is) -> u32 {
        let id = self.new(is);
        let registry = self.g.registry;
        self.w.req(registry, 0).u(name).s(iface).u(version).u(id);
        id
    }

    fn global(&mut self, name: u32, iface: &str, v: u32) {
        match iface {
            "wl_compositor" => self.g.compositor = self.bind(name, iface, v.min(6), Is::Dead),
            "wl_shm" => self.g.shm = self.bind(name, iface, 1, Is::Dead),
            "wl_seat" if self.g.seat == 0 => self.g.seat = self.bind(name, iface, v.min(8), Is::Seat),
            "wl_output" => {
                let o = self.bind(name, iface, v.min(4), Is::Output);
                self.outputs.push(Output { name, id: o, width: 0.0, height: 1080.0, scale: 1.0 });
            }
            "zwlr_layer_shell_v1" => self.g.layers = self.bind(name, iface, v.min(4), Is::Dead),
            "xdg_wm_base" => self.g.xdg = self.bind(name, iface, v.min(3), Is::XdgBase),
            "ext_background_effect_manager_v1" => self.g.blur = self.bind(name, iface, 1, Is::Effects),
            "org_kde_kwin_blur_manager" => self.g.old_blur = self.bind(name, iface, 1, Is::Dead),
            "wp_fractional_scale_manager_v1" => self.g.fractional = self.bind(name, iface, 1, Is::Dead),
            "wp_viewporter" => self.g.viewporter = self.bind(name, iface, 1, Is::Dead),
            "wp_single_pixel_buffer_manager_v1" => self.g.pixel = self.bind(name, iface, 1, Is::Dead),
            "wp_cursor_shape_manager_v1" => self.g.cursors = self.bind(name, iface, 1, Is::Dead),
            "zwp_keyboard_shortcuts_inhibit_manager_v1" => self.g.inhibit = self.bind(name, iface, 1, Is::Dead),
            "xdg_activation_v1" => self.g.activation = self.bind(name, iface, 1, Is::Dead),
            "wl_data_device_manager" => self.g.data_manager = self.bind(name, iface, v.min(3), Is::Dead),
            "ext_data_control_manager_v1" => {
                self.g.data_control = self.bind(name, iface, 1, Is::Dead);
                self.g.data_control_ext = true;
            }
            "zwlr_data_control_manager_v1" if !self.g.data_control_ext => self.g.data_control = self.bind(name, iface, v.min(2), Is::Dead),
            "org_kde_plasma_window_management" => {
                self.windows.plasma = self.bind(name, iface, v.min(16), Is::PlasmaWindows);
            }
            "zwlr_foreign_toplevel_manager_v1" => {
                self.windows.wlr = self.bind(name, iface, v.min(3), Is::WlrWindows);
            }
            _ => {}
        }
    }

    pub(super) fn event(&mut self, id: u32, op: u16, mut a: Args) {
        if id == 1 {
            match op {
                0 => {
                    let (o, code) = (a.u(), a.u());
                    eprintln!("zeph: the compositor refused a request: {} ({:?}, code {code})", a.s(), self.is.get(&o));
                    self.lost = true;
                }
                _ => {
                    let gone = a.u();
                    self.is.remove(&gone);
                    self.w.recycle(gone);
                }
            }
            return;
        }
        let Some(is) = self.is.get(&id).copied() else { return };
        match is {
            Is::Registry if op == 0 => {
                let (n, i, v) = (a.u(), a.s(), a.u());
                self.global(n, &i, v);
            }
            Is::Registry => {
                let n = a.u();
                self.outputs.retain(|o| o.name != n);
            }
            Is::Sync => {
                self.synced = true;
                self.dead(id);
            }
            Is::Seat if op == 0 => self.capabilities(a.u()),
            Is::Keyboard => self.keyboard_event(op, a),
            Is::Pointer => self.pointer_event(op, a),
            Is::XdgBase => {
                let s = a.u();
                self.w.req(id, 3).u(s);
            }
            Is::LayerSurface | Is::XdgSurface => {
                if is == Is::LayerSurface && op == 1 {
                    self.out.push(Event::Dismissed);
                    return;
                }
                let s = a.u();
                self.w.req(id, if is == Is::LayerSurface { 6 } else { 4 }).u(s);
                if let Some(p) = &mut self.panel {
                    if p.role == id {
                        p.asked = p.coming.take().or(p.asked);
                    }
                    if p.role == id && !p.configured {
                        p.configured = true;
                        self.out.push(Event::Ready);
                    }
                }
            }
            Is::Toplevel if op == 0 => {
                let (w, h, states) = (a.i().max(0) as u32, a.i().max(0) as u32, a.list());
                if let Some(p) = self.panel.as_mut().filter(|p| p.top == id && self.sizing.is_some()) {
                    // Maximized and fullscreen are 1 and 2, held to a side 5 to 8.
                    let full = states.iter().any(|s| matches!(s, 1 | 2 | 5..=8));
                    p.coming = Some((w, h, full, states.contains(&1)));
                }
            }
            Is::Toplevel if op == 1 => self.out.push(Event::Dismissed),
            Is::Catcher(i) => {
                if op == 1 {
                    return;
                }
                let (s, w, h) = (a.u(), a.u(), a.u());
                self.w.req(id, 6).u(s);
                if let Some(c) = self.catchers.get(i) {
                    let (surface, viewport, buffer) = (c.surface, c.viewport, c.buffer);
                    self.w.req(viewport, 2).i(w.max(1) as i32).i(h.max(1) as i32);
                    self.w.req(surface, 1).u(buffer).i(0).i(0);
                    self.w.req(surface, 6);
                }
            }
            Is::FrameCallback => {
                self.dead(id);
                if let Some(p) = &mut self.panel {
                    p.waiting = false;
                    self.out.push(Event::Frame);
                }
            }
            Is::Buffer(i) => {
                if let Some(b) = self.panel.as_mut().and_then(|p| p.buffers.get_mut(i)).filter(|b| b.id == id) {
                    b.busy = false;
                }
            }
            Is::Scale => {
                let s = a.u() as f32 / 120.0;
                self.rescale(s);
            }
            Is::Output => {
                let Some(o) = self.outputs.iter_mut().find(|o| o.id == id) else { return };
                match op {
                    1 if a.u() & 1 != 0 => {
                        o.width = a.i() as f32;
                        o.height = a.i() as f32;
                    }
                    3 => o.scale = a.i().max(1) as f32,
                    _ => {}
                }
            }
            Is::Surface if op == 0 => self.last_output = a.u(),
            Is::Surface if op == 2 && self.g.fractional == 0 => {
                let s = a.i() as f32;
                self.rescale(s);
            }
            Is::Device => self.device_event(op, a),
            Is::Offer if op == 0 => {
                let m = a.s();
                if let Some(o) = self.offers.get_mut(&id) {
                    o.push(m);
                }
            }
            Is::Source => self.source_event(id, op, a),
            Is::Token => {
                self.token = Some(a.s());
                self.synced = true;
            }
            Is::PlasmaWindows | Is::PlasmaWindow | Is::WlrWindows | Is::WlrWindow => crate::linux::windows::event(self, id, is, op, a),
            _ => {}
        }
    }
}
