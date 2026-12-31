//! What moves or changes by itself.

use super::App;
use super::menus::Over;
use crate::tools;
use crate::ui::kit;
use crate::ui::spring::Spring;
use std::time::{Duration, Instant};

/// How many seconds a message is there.
pub const SAID: f32 = 1.9;

impl App {
    /// Move everything that moves. Returns whether more frames are needed.
    pub fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |l| (now - l).as_secs_f32()).min(0.05);
        self.last_frame = Some(now);
        self.kit.now = now;
        self.caret_was = self.caret_on();
        self.menu.grow.to = if matches!(self.menu.over, Over::None) { 0.0 } else { 1.0 };
        if !self.animate {
            self.menu.grow.jump(self.menu.grow.to);
            self.springs().into_iter().for_each(|s| s.jump(s.to));
        }
        self.menu.grow.step(dt, 0.004);
        if !matches!(self.menu.over, Over::None) {
            self.menu.shade = self.menu.over.clone();
        } else if !self.menu.grow.moving() {
            self.menu.shade = Over::None;
        }
        self.springs().into_iter().for_each(|s| s.step(dt, 0.25));
        self.say.take_if(|s| now.saturating_duration_since(s.1).as_secs_f32() >= SAID);
        let looking = self.step_viewer(dt);
        let fading = self.say.is_some() && self.say_rests().is_none();
        let moving = looking || self.menu.grow.moving() || self.springs().iter().any(|s| s.moving());
        if !moving && !fading {
            self.last_frame = None;
        }
        moving || fading || self.bar_fades() || self.kit.pics.more
    }

    /// What moves by pixels: all but the menu.
    fn springs(&mut self) -> [&mut Spring; 7] {
        let l = &mut self.list;
        [&mut self.height, &mut l.scroll, &mut self.reader.scroll, &mut l.sel_x, &mut l.sel_y, &mut l.sel_w, &mut l.sel_h]
    }

    /// How long a message stays as it is, when it neither comes nor goes.
    fn say_rests(&self) -> Option<Duration> {
        kit::told_rests(self.say.as_ref()?.1.elapsed(), SAID)
    }

    fn bar_fades(&self) -> bool {
        self.list.bar_until.is_some_and(|t| t.saturating_duration_since(Instant::now()) < Duration::from_millis(250))
    }

    /// Notice what changed only because time passed.
    pub fn tick(&mut self) {
        crate::tools::stt::acts::drain_live(self);
        let caret = self.caret_on();
        if caret != self.caret_was {
            self.caret_was = caret;
            self.dirty = true;
        }
        self.follow_players();
        // It begins to go.
        self.dirty |= self.say.is_some() && self.say_rests().is_none();
        if self.reader.due.is_some_and(|t| t <= Instant::now()) {
            self.reader.due = None;
            self.dirty = true;
        }
        if self.bar_fades() {
            self.dirty = true;
            if self.list.bar_until.is_some_and(|t| t <= Instant::now()) {
                self.list.bar_until = None;
            }
        }
    }

    /// How long nothing will change by itself, in milliseconds.
    pub fn idle(&self) -> u32 {
        let blink = 530 - (self.blink.elapsed().as_millis() % 530) as u32;
        let bar = self.list.bar_until.map_or(u32::MAX, |t| t.saturating_duration_since(Instant::now()).saturating_sub(Duration::from_millis(250)).as_millis() as u32 + 1);
        let bar = tools::of(self.mode).and_then(|f| f.beat()).map_or(bar, |b| bar.min(b));
        let bar = if self.tools.stt.listening || self.tools.stt.loading { bar.min(500) } else { bar };
        let bar = self.reader.due.map_or(bar, |t| bar.min(t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1));
        let bar = self.say_rests().map_or(bar, |t| bar.min(t.as_millis() as u32 + 1));
        // A caret that blinks forever keeps the machine awake for nothing.
        if self.blink.elapsed() > Duration::from_secs(12) { bar.min(60_000) } else { blink.min(bar).max(1) }
    }

    pub fn caret_on(&self) -> bool {
        let t = self.blink.elapsed();
        t > Duration::from_secs(12) || (t.as_millis() / 530).is_multiple_of(2)
    }
}
