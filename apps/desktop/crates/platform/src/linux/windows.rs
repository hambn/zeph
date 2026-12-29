//! Open windows, from KWin's own protocol or the one wlroots desktops share.

use crate::linux::client::{Client, Is};
use crate::linux::wire::Args;
use host::{Event, Window, WindowAction};
use std::collections::HashMap;

#[derive(Default)]
pub struct Windows {
    pub plasma: u32,
    pub wlr: u32,
    open: HashMap<u32, Entry>,
    count: u64,
}

#[derive(Default)]
struct Entry {
    w: Window,
    ready: bool,
    hidden: bool,
    /// When it was last in front, for ordering.
    used: u64,
}

impl Windows {
    pub fn available(&self) -> bool {
        self.plasma != 0 || self.wlr != 0
    }

    pub fn list(&self) -> Vec<Window> {
        let mut v: Vec<&Entry> = self.open.values().filter(|e| e.ready && !e.hidden && !e.w.title.is_empty() && e.w.app != "zeph").collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.used));
        v.into_iter().map(|e| e.w.clone()).collect()
    }
}

pub fn event(c: &mut Client, id: u32, is: Is, op: u16, mut a: Args) {
    match (is, op) {
        (Is::PlasmaWindows, 1 | 4) => {
            // Version 13 and later name windows by uuid.
            let _ = a.u();
            if op == 4 {
                let uuid = a.s();
                let w = c.new(Is::PlasmaWindow);
                c.w.req(id, 2).u(w).s(&uuid);
                c.windows.open.insert(w, Entry { w: Window { id: uuid, ..Default::default() }, ..Default::default() });
            }
        }
        (Is::PlasmaWindow, _) => {
            c.windows.count += 1;
            let n = c.windows.count;
            let Some(e) = c.windows.open.get_mut(&id) else { return };
            match op {
                0 => e.w.title = a.s(),
                1 => e.w.app = a.s().trim_end_matches(".desktop").to_string(),
                2 => {
                    let s = a.u();
                    let active = s & 1 != 0;
                    if active {
                        e.used = n;
                    }
                    e.w.active = active;
                    e.w.minimized = s & 2 != 0;
                    e.hidden = s & (1 << 12 | 1 << 18) != 0; // kept off the taskbar or the switcher
                }
                5 => {
                    c.windows.open.remove(&id);
                    c.w.req(id, 7);
                    c.dead(id);
                }
                6 => e.ready = true,
                _ => return,
            }
            c.out.push(Event::WindowsChanged);
        }
        (Is::WlrWindows, 0) => {
            let w = a.u();
            c.is.insert(w, Is::WlrWindow);
            c.windows.open.insert(w, Entry { w: Window { id: w.to_string(), ..Default::default() }, ..Default::default() });
        }
        (Is::WlrWindow, _) => {
            c.windows.count += 1;
            let n = c.windows.count;
            let Some(e) = c.windows.open.get_mut(&id) else { return };
            match op {
                0 => e.w.title = a.s(),
                1 => e.w.app = a.s(),
                4 => {
                    let s: Vec<u32> = a.bytes().chunks_exact(4).map(|b| u32::from_ne_bytes(b.try_into().unwrap())).collect();
                    e.w.minimized = s.contains(&1);
                    e.w.active = s.contains(&2);
                    if e.w.active {
                        e.used = n;
                    }
                }
                5 => {
                    e.ready = true;
                    c.out.push(Event::WindowsChanged);
                }
                6 => {
                    c.windows.open.remove(&id);
                    c.w.req(id, 7);
                    c.is.remove(&id);
                    c.out.push(Event::WindowsChanged);
                }
                _ => {}
            }
        }
        _ => {}
    }
}

pub fn act(c: &mut Client, id: &str, action: WindowAction) {
    let Some(w) = c.windows.open.iter().find(|e| e.1.w.id == id).map(|e| *e.0) else { return };
    let seat = c.g.seat;
    if c.windows.plasma != 0 {
        match action {
            // Active is flag 1 and minimized is flag 2.
            WindowAction::Activate => {
                c.w.req(w, 0).u(2).u(0);
                c.w.req(w, 0).u(1).u(1);
            }
            WindowAction::Minimize => drop(c.w.req(w, 0).u(2).u(2)),
            WindowAction::Close => drop(c.w.req(w, 4)),
        }
    } else {
        match action {
            WindowAction::Activate => drop(c.w.req(w, 4).u(seat)),
            WindowAction::Minimize => drop(c.w.req(w, 2)),
            WindowAction::Close => drop(c.w.req(w, 5)),
        }
    }
}
