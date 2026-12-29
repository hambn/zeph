//! Plasma: its shortcut service, its settings pages, its screens and windows.

mod cbor;
mod panels;
mod shortcuts;
mod sites;
pub use panels::{has_panels, panels, stamp};
pub use shortcuts::{Keys, shortcuts};
pub use sites::sites;

use crate::linux::bus::{Bus, V, options, s};
use engine::dirs;
use std::io::Read;
use std::os::fd::AsRawFd;

/// What Plasma keeps for every program that wants to look like it.
fn globals() -> String {
    std::fs::read_to_string(dirs::config().join("kdeglobals")).unwrap_or_default()
}

/// A colour written as "61,174,233", as 0xrrggbb.
fn color(text: &str, key: &str) -> Option<u32> {
    let v: Vec<u32> = text.lines().find_map(|l| l.strip_prefix(key))?.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    (v.len() >= 3 && v.iter().all(|c| *c < 256)).then(|| v[0] << 16 | v[1] << 8 | v[2])
}

pub fn accent() -> Option<u32> {
    color(&globals(), "AccentColor=")
}

pub fn window_colors() -> Option<(u32, u32)> {
    let text = globals();
    let part = text.split("[Colors:Window]").nth(1)?.split("\n[").next()?;
    let main = color(part, "BackgroundNormal=")?;
    Some((color(part, "BackgroundAlternate=").unwrap_or(main), main))
}

pub fn animations() -> bool {
    !globals().lines().any(|l| l.trim() == "AnimationDurationFactor=0")
}

/// Every screen Plasma can dim, to this part of its brightest. False if none.
pub fn brightness(k: f64) -> bool {
    let mut done = false;
    if let Ok(mut b) = Bus::session() {
        const D: &str = "org.kde.ScreenBrightness";
        const P: &str = "/org/kde/ScreenBrightness";
        let list = b.property(D, P, D, "DisplaysDBusNames").map(|v| v.list().iter().map(|n| n.str().to_string()).collect::<Vec<_>>()).unwrap_or_default();
        for n in list {
            let (path, iface) = (format!("{P}/{n}"), "org.kde.ScreenBrightness.Display");
            let Some(most) = b.property(D, &path, iface, "MaxBrightness").ok().and_then(|v| v.num()) else { continue };
            done |= b.call(D, &path, iface, "SetBrightness", &[V::I32((most * k).round() as i32), V::U32(0)]).is_ok();
        }
    }
    done
}

/// A window's picture: width, height, premultiplied pixels.
pub fn preview(window: &str) -> Option<(usize, usize, Vec<u32>)> {
    let mut b = Bus::session().ok()?;
    let (read, write) = sys::pipe().ok()?;
    let reader = std::thread::Builder::new().stack_size(128 << 10).spawn(move || {
        let mut d = Vec::new();
        let _ = std::fs::File::from(read).take(200 << 20).read_to_end(&mut d);
        d
    });
    let o = options(vec![("include-decoration", V::Bool(true)), ("include-cursor", V::Bool(false)), ("include-shadow", V::Bool(false))]);
    let r = b.call_with("org.kde.KWin", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2", "CaptureWindow", &[s(window), o, V::Fd(0)], &[write.as_raw_fd()], 1500);
    drop(write);
    let data = reader.ok()?.join().ok()?;
    let r = r.ok()?.body.into_iter().next()?;
    let n = |k: &str| r.get(k).and_then(|v| v.plain().num()).map(|v| v as usize);
    let (w, h, stride) = (n("width")?, n("height")?, n("stride")?);
    if w == 0 || h == 0 || stride < w * 4 || data.len() < stride * h || r.get("type")?.plain().str() != "raw" {
        return None;
    }
    // Qt's formats: 4 has no alpha, 5 is straight, 6 premultiplied.
    let format = n("format")?;
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        for p in data[y * stride..y * stride + w * 4].chunks_exact(4) {
            let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
            // From 16 on the same three start with red.
            let v = if format >= 16 { v & 0xff00_ff00 | (v & 255) << 16 | v >> 16 & 255 } else { v };
            px.push(match format {
                4 | 16 => v | 0xff00_0000,
                5 | 17 => {
                    let a = v >> 24;
                    let c = |s: u32| (v >> s & 255) * a / 255;
                    a << 24 | c(16) << 16 | c(8) << 8 | c(0)
                }
                _ => v,
            });
        }
    }
    Some((w, h, px))
}
