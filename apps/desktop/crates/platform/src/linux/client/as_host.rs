//! What the app asks of any system it draws on, answered here.

use super::Client;
use host::{Clip, Cursor, Event, Frame, Host, Part, Place, Shape, Sticker, Window, WindowAction};
use std::time::{Duration, Instant};

impl Host for Client {
    fn show(&mut self, w: u32, h: u32, glass: Shape, place: Place, token: Option<&str>) {
        if self.panel.is_none() {
            self.open((w, h), glass, place, token);
        }
    }

    fn hide(&mut self) {
        self.close();
    }

    fn visible(&self) -> bool {
        self.panel.is_some()
    }

    fn blurs(&self) -> bool {
        // Hyprland blurs by a rule on the surface's name, not by request.
        self.g.blur != 0 || self.g.old_blur != 0 || std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
    }

    fn ready(&self) -> bool {
        !self.drag.as_ref().is_some_and(|d| d.aside) && self.panel.as_ref().is_some_and(|p| p.configured && !p.waiting && p.buffer.is_some())
    }

    fn draw(&mut self, glass: &[Shape], paint: &mut dyn FnMut(Frame) -> Vec<Part>) {
        if self.ready() {
            self.place(glass);
            self.fill(paint);
        }
    }

    fn cursor(&mut self, c: Cursor) {
        if self.cursor != c {
            self.cursor = c;
            self.set_cursor();
        }
    }

    fn copy(&mut self, c: &Clip) {
        self.offer_copy(c);
    }

    fn drag(&mut self, files: &[String], picture: Sticker) -> bool {
        self.start_drag(files, picture)
    }

    fn windows(&self) -> Vec<Window> {
        self.windows.list()
    }

    fn window(&mut self, id: &str, action: WindowAction) {
        crate::linux::windows::act(self, id, action);
        let _ = self.w.flush();
    }

    fn focus_token(&mut self) -> Option<String> {
        self.ask_token()
    }

    fn events(&mut self, timeout: Option<u32>, out: &mut Vec<Event>) {
        if self.out.is_empty() {
            let now = Instant::now();
            let due = self.held.map(|h| h.1.saturating_duration_since(now).as_millis() as u32);
            self.pump(match (timeout, due) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            });
        }
        if let Some((code, at)) = self.held {
            if Instant::now() >= at {
                self.press(code);
                self.held = Some((code, at + Duration::from_micros(1_000_000 / self.repeat.0.max(1) as u64)));
            }
        }
        out.append(&mut self.out);
    }
}
