//! The wheel, and the scrollbars.

use super::{ControlApp, MENU_ROWS};
use super::parts::{Drag, Menu, Scrolls};
use crate::control::view;
use crate::prefs;
use crate::ui::kit::thumb;
use paint::canvas::Rect;

impl ControlApp {
    /// Where a scrolling part stands, how far it is, and how long it is.
    fn extent(&self, w: Scrolls) -> (Rect, f32, f32) {
        let page = view::page_view(self);
        match w {
            Scrolls::Side => (view::side_view(self), self.side.at, self.side_total),
            Scrolls::Page => (page, self.scroll.at, self.total),
            Scrolls::Read => (paint::canvas::rect(page.x, page.y + 2.0, page.w, self.reader.high()), self.reader.scroll.at, self.reader.total()),
        }
    }

    pub(super) fn scroll_to(&mut self, w: Scrolls, to: f32, smooth: bool) {
        let (view, _, total) = self.extent(w);
        let to = to.clamp(0.0, (total - view.h).max(0.0));
        let s = match w {
            Scrolls::Side => &mut self.side,
            Scrolls::Page => &mut self.scroll,
            Scrolls::Read => &mut self.reader.scroll,
        };
        if smooth { s.to = to } else { s.jump(to) }
        self.dirty = true;
    }

    /// A press on a scrollbar takes it, or turns a page towards the pointer.
    pub(super) fn grab(&mut self, w: Scrolls) {
        let Some((_, y)) = self.mouse else { return };
        let (view, at, total) = self.extent(w);
        let (top, high) = thumb(view, at, total);
        if y >= top && y < top + high {
            self.drag = Some(Drag::Bar(w, y - top));
        } else {
            self.scroll_to(w, at + if y < top { -view.h } else { view.h } * 0.85, true);
        }
    }

    pub(super) fn pull(&mut self, w: Scrolls, top: f32) {
        let (view, _, total) = self.extent(w);
        let room = view.h - thumb(view, 0.0, total).1 - 8.0;
        if room > 0.0 {
            self.scroll_to(w, (top - view.y - 4.0) / room * (total - view.h), false);
        }
    }

    /// The wheel or a touchpad.
    pub(super) fn scrolled(&mut self, dy: f32, smooth: bool) {
        if let Some(Menu::Pick(p, _)) = &self.menu {
            let most = prefs::choices(p).len().saturating_sub(MENU_ROWS);
            self.first = if dy > 0.0 { (self.first + 1).min(most) } else { self.first.saturating_sub(1) };
            self.dirty = true;
        }
        if self.menu.is_some() {
            return;
        }
        let side = self.mouse.is_some_and(|m| m.0 < view::split(self));
        if !side && self.guide && self.feature().is_some() {
            self.reader.by(dy * if smooth { 1.0 } else { 5.0 }, smooth);
            self.dirty = true;
            return;
        }
        let (side_high, page_high) = (view::side_view(self).h, view::page_view(self).h);
        let (s, total, view) = if side { (&mut self.side, self.side_total, side_high) } else { (&mut self.scroll, self.total, page_high) };
        let to = (s.to + if smooth { dy } else { dy * 5.0 }).clamp(0.0, (total - view).max(0.0));
        if smooth { s.jump(to) } else { s.to = to }
        self.dirty = true;
    }
}
