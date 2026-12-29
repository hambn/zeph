//! Passing the focus on, and taking it when another program does.

use super::{Client, Is};
use std::time::{Duration, Instant};

impl Client {
    /// The permission for a program about to start to come to the front.
    pub(super) fn ask_token(&mut self) -> Option<String> {
        let (m, s, seat) = (self.g.activation, self.panel.as_ref()?.surface, self.g.seat);
        if m == 0 {
            return None;
        }
        let t = self.new(Is::Token);
        self.w.req(m, 1).u(t);
        let serial = self.serial;
        self.w.req(t, 0).u(serial).u(seat);
        self.w.req(t, 2).u(s);
        self.w.req(t, 3);
        self.token = None;
        let start = Instant::now();
        while self.token.is_none() && !self.lost && start.elapsed() < Duration::from_millis(100) {
            self.pump(Some(50));
        }
        self.destroy(t, 4);
        self.token.take()
    }

    /// Come to the front, with the permission another program was given.
    pub fn raise(&mut self, token: &str) {
        let Some(surface) = self.panel.as_ref().map(|p| p.surface) else { return };
        if !token.is_empty() {
            self.activate(surface, token);
            let _ = self.w.flush();
        }
    }

    pub(super) fn activate(&mut self, surface: u32, token: &str) {
        let a = self.g.activation;
        if a != 0 {
            self.w.req(a, 2).s(token).u(surface);
        }
    }
}
