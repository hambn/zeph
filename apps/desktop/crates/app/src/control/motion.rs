//! What moves or changes by itself.

use super::ControlApp;
use super::parts::Nav;
use crate::prefs;
use crate::ui::kit;
use crate::ui::spring::Spring;
use std::time::Instant;

/// How many seconds a message is there.
pub const SAID: f32 = 2.6;

impl ControlApp {
    /// Whether the tool or model capability of this page is turned off.
    pub fn sleeping(&self) -> bool {
        match self.at {
            Nav::Prefs(i) => self.pages[i].mode.and_then(|m| m.about()).is_some_and(|m| {
                !self.on(&prefs::switch(m))
                    || (m.mode == crate::item::Mode::Ocr && !self.on(crate::models::OCR_ENABLED))
                    || (m.mode == crate::item::Mode::Stt && !self.on(crate::models::STT_ENABLED))
            }),
            Nav::Models => !self.on(crate::models::OCR_ENABLED),
            Nav::SttModels => !self.on(crate::models::STT_ENABLED),
            Nav::TtsModels => !self.on(crate::models::TTS_ENABLED),
            _ => false,
        }
    }

    pub fn caret_on(&self) -> bool {
        self.kit.now.saturating_duration_since(self.typed).as_millis() / 530 % 2 == 0
    }

    /// How long nothing will change by itself, in milliseconds.
    pub fn idle(&mut self) -> Option<u32> {
        let said = self.say.as_ref().map(|s| kit::told_rests(s.1.elapsed(), SAID).map_or(1, |t| t.as_millis() as u32 + 1));
        self.dirty |= said.is_some();
        self.rests().into_iter().chain(said).min()
    }

    fn rests(&mut self) -> Option<u32> {
        if self.typing.is_some() {
            self.dirty = true;
            return Some(530 - (self.typed.elapsed().as_millis() % 530) as u32);
        }
        if let Some(t) = self.look_at_load() {
            return Some(t);
        }
        if let Some(t) = self.reader.due.filter(|_| self.guide) {
            self.dirty = true;
            return Some(t.saturating_duration_since(Instant::now()).as_millis() as u32);
        }
        None
    }

    /// Move everything that moves; whether there is more to come.
    pub fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |l| (now - l).as_secs_f32()).min(0.05);
        self.last_frame = Some(now);
        self.kit.now = now;
        self.grow.to = if self.menu.is_some() { 1.0 } else { 0.0 };
        if self.menu.is_some() {
            self.shade = self.menu.clone();
        }
        let mut all: Vec<(&mut Spring, f32)> = self.turns.values_mut().map(|s| (s, 0.004)).collect();
        all.extend([(&mut self.grow, 0.004), (&mut self.scroll, 0.25), (&mut self.side, 0.25), (&mut self.reader.scroll, 0.25)]);
        let mut moving = false;
        for (s, small) in all {
            if self.animate { s.step(dt, small) } else { s.jump(s.to) }
            moving |= s.moving();
        }
        if self.menu.is_none() && !self.grow.moving() {
            self.shade = None;
        }
        self.say.take_if(|s| now.saturating_duration_since(s.1).as_secs_f32() >= SAID);
        let said = self.say.as_ref().is_some_and(|s| kit::told_rests(s.1.elapsed(), SAID).is_none());
        if !moving && !said {
            self.last_frame = None;
        }
        moving || said
    }
}
