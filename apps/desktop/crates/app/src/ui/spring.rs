//! Movement that settles by itself.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub at: f32,
    speed: f32,
    pub to: f32,
    /// Higher is quicker.
    pub pull: f32,
}

impl Spring {
    pub const fn new(at: f32, pull: f32) -> Spring {
        Spring { at, speed: 0.0, to: at, pull }
    }

    pub fn jump(&mut self, to: f32) {
        self.at = to;
        self.to = to;
        self.speed = 0.0;
    }

    pub fn moving(&self) -> bool {
        self.at != self.to
    }

    /// Move on by `dt` seconds, exactly as a critically damped spring would.
    pub fn step(&mut self, dt: f32, small: f32) {
        if !self.moving() {
            return;
        }
        let (w, d) = (self.pull, self.at - self.to);
        let e = (-w * dt).exp();
        let b = self.speed + w * d;
        self.at = self.to + (d + b * dt) * e;
        self.speed = (self.speed - w * b * dt) * e;
        if (self.at - self.to).abs() < small && self.speed.abs() < small * 30.0 {
            self.jump(self.to);
        }
    }
}
