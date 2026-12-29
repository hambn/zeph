//! A window that goes on in a newer version of the program: the connection to
//! the desktop is left open and named to the program that comes next, in the
//! same process. The window never closes; its last picture stays until the new
//! one is painted.

use super::{Client, Is, Panel, Sizing};
use crate::linux::wire::Wire;

/// Changes with what the words of `leave` mean. Both programs have to agree.
pub const HANDOVER: &str = "1";
const WORDS: usize = 18;

impl Client {
    /// Give up all but the window, and say in words what the next program needs
    /// to go on with it. Without them this one can't go on either.
    pub fn leave(&mut self) -> Option<String> {
        // The next program asks for its own; what these still say is not heard.
        for (id, op) in [(self.cursor_device, 0), (self.pointer, 1), (self.keyboard, 0), (self.device, 1), (self.plain_device, 2)] {
            self.destroy(id, op);
        }
        let op = if self.device == 0 { 2 } else { 1 };
        for o in std::mem::take(&mut self.offers).into_keys() {
            self.destroy(o, op);
        }
        let wlr = self.windows.wlr;
        if wlr != 0 {
            self.w.req(wlr, 0);
        }
        // Nothing may be left that was read here and only in part.
        for _ in 0..20 {
            self.round_trip();
            if self.w.all_read() && self.panel.as_ref()?.coming.is_none() {
                break;
            }
        }
        if self.lost || !self.w.all_read() {
            return None;
        }
        let next = self.w.next_id();
        let p = self.panel.as_ref().filter(|p| p.top != 0 && p.configured)?;
        let (w, h) = (p.size.0 - p.margin[0] - p.margin[2], p.size.1 - p.margin[1] - p.margin[3]);
        let buffer = |i: usize| p.buffers.get(i).map_or(0, |b| b.id);
        let words: [u32; WORDS] = [
            self.w.fd() as u32,
            next,
            p.surface,
            p.role,
            p.top,
            p.base,
            p.viewport,
            p.fractional,
            p.effect,
            w,
            h,
            p.state.0 as u32,
            p.state.1 as u32,
            p.floating.0,
            p.floating.1,
            (p.scale * 120.0).round() as u32,
            buffer(0),
            buffer(1),
        ];
        sys::pass_on(self.w.fd()).ok()?;
        Some(words.map(|w| w.to_string()).join(" "))
    }

    /// Go on with the window that the program before left.
    pub fn resume(words: &str, sizing: Sizing) -> std::io::Result<Client> {
        let words: Vec<u32> = words.split(' ').filter_map(|w| w.parse().ok()).collect();
        let Ok([fd, next, surface, role, top, base, viewport, fractional, effect, w, h, full, maximized, fw, fh, scale, one, two]) = <[u32; WORDS]>::try_from(words) else {
            return Err(std::io::Error::other("cannot read what the version before left"));
        };
        let mut c = Client::over(Wire::adopt(fd as i32, next)?)?;
        c.is.extend([(surface, Is::Surface), (role, Is::XdgSurface), (top, Is::Toplevel), (base, Is::XdgBase), (fractional, Is::Scale)].into_iter().filter(|i| i.0 != 0));
        c.panel = Some(Panel {
            surface,
            role,
            top,
            base,
            viewport,
            fractional,
            effect,
            // Not yet known to fit: the size is taken on like one asked for.
            size: (0, 0),
            scale: scale as f32 / 120.0,
            pixels: (0, 0),
            pool: 0,
            buffers: Vec::new(),
            fresh: true,
            configured: true,
            waiting: false,
            focused: false,
            glass: Vec::new(),
            margin: [0; 4],
            floating: (fw, fh),
            asked: Some((w, h, full != 0, maximized != 0)),
            coming: None,
            state: (false, false),
        });
        c.former = [one, two].into_iter().filter(|b| *b != 0).collect();
        c.greet()?;
        c.w.req(top, 8).i(sizing.min.0.min(w) as i32).i(sizing.min.1.min(h) as i32);
        c.sizing = Some(sizing);
        c.resize();
        Ok(c)
    }
}
