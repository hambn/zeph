//! What moves or changes by itself.

use super::App;
use super::menus::Over;
use crate::features;
use std::time::{Duration, Instant};

impl App {
    /// Move everything that moves. Returns whether more frames are needed.
    pub fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |l| (now - l).as_secs_f32()).min(0.05);
        self.last_frame = Some(now);
        self.menu.to = if matches!(self.over, Over::None) { 0.0 } else { 1.0 };
        if !self.animate {
            for s in [&mut self.menu, &mut self.height, &mut self.scroll, &mut self.reader.scroll, &mut self.sel_x, &mut self.sel_y, &mut self.sel_w, &mut self.sel_h] {
                s.jump(s.to);
            }
        }
        self.menu.step(dt, 0.004);
        if !matches!(self.over, Over::None) {
            self.shade = self.over.clone();
        } else if !self.menu.moving() {
            self.shade = Over::None;
        }
        for s in [&mut self.height, &mut self.scroll, &mut self.reader.scroll, &mut self.sel_x, &mut self.sel_y, &mut self.sel_w, &mut self.sel_h] {
            s.step(dt, 0.25);
        }
        let fading = self.say.as_ref().is_some_and(|s| s.1.elapsed() < Duration::from_millis(1900));
        if !fading {
            self.say = None;
        }
        let moving = [&self.menu, &self.height, &self.scroll, &self.reader.scroll, &self.sel_x, &self.sel_y, &self.sel_w, &self.sel_h].iter().any(|s| s.moving());
        if !moving && !fading {
            self.last_frame = None;
        }
        moving || fading || self.bar_fades() || self.kit.pics.more
    }

    fn bar_fades(&self) -> bool {
        self.bar_until.is_some_and(|t| t.saturating_duration_since(Instant::now()) < Duration::from_millis(250))
    }

    /// Notice what changed only because time passed.
    pub fn tick(&mut self) {
        let caret = self.caret_on();
        if caret != self.caret_was {
            self.caret_was = caret;
            self.dirty = true;
        }
        self.follow_players();
        if self.reader.due.is_some_and(|t| t <= Instant::now()) {
            self.reader.due = None;
            self.dirty = true;
        }
        if self.bar_fades() {
            self.dirty = true;
            if self.bar_until.is_some_and(|t| t <= Instant::now()) {
                self.bar_until = None;
            }
        }
    }

    /// How long nothing will change by itself, in milliseconds.
    pub fn idle(&self) -> u32 {
        let blink = 530 - (self.blink.elapsed().as_millis() % 530) as u32;
        let bar = self.bar_until.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).saturating_sub(Duration::from_millis(250)).as_millis() as u32 + 1);
        let bar = features::of(self.mode).and_then(|f| f.beat()).map_or(bar, |b| bar.min(b));
        let bar = self.reader.due.map_or(bar, |t| bar.min(t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1));
        // A caret that blinks forever keeps the machine awake for nothing.
        if self.blink.elapsed() > Duration::from_secs(12) { bar.min(60_000) } else { blink.min(bar).max(1) }
    }

    pub fn caret_on(&self) -> bool {
        let t = self.blink.elapsed();
        t > Duration::from_secs(12) || (t.as_millis() / 530).is_multiple_of(2)
    }
}
