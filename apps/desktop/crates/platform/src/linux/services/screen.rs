//! How bright the screen is, and a colour from it.

use super::power::LOGIN;
use super::said;
use crate::linux::bus::{Bus, V, options, s};
use crate::linux::desktops;
use host::system::Outcome;

/// Every screen that can, to this many hundredths.
pub fn brightness(percent: u32) -> Outcome<()> {
    let k = percent.min(100) as f64 / 100.0;
    if desktops::brightness(k) {
        return Ok(());
    }
    // A laptop's own panel, on any desktop.
    let dir = std::fs::read_dir("/sys/class/backlight").ok().and_then(|mut d| d.next()?.ok());
    let Some(dir) = dir else { return Err("no screen here can be dimmed by software".into()) };
    let most: f64 = std::fs::read_to_string(dir.path().join("max_brightness")).ok().and_then(|t| t.trim().parse().ok()).ok_or("the screen does not say how bright it gets")?;
    let mut b = Bus::system().map_err(said)?;
    let name = dir.file_name().to_string_lossy().into_owned();
    // Never quite dark: the screen should stay readable.
    let level = V::U32((most * k).max(most * 0.01).round() as u32);
    b.call(LOGIN.0, "/org/freedesktop/login1/session/auto", "org.freedesktop.login1.Session", "SetBrightness", &[s("backlight"), s(&name), level]).map(|_| ()).map_err(said)
}

/// Let a colour be picked anywhere on the screen. `None` when it was called off.
pub fn pick_color() -> Outcome<Option<u32>> {
    let mut b = Bus::session().map_err(said)?;
    let rgb = |v: &V| {
        let c: Vec<u32> = v.plain().list().iter().filter_map(|x| x.num()).map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u32).collect();
        (c.len() == 3).then(|| c[0] << 16 | c[1] << 8 | c[2])
    };
    b.listen("type='signal',interface='org.freedesktop.portal.Request',member='Response'").map_err(said)?;
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    let r = b.call(PORTAL, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Screenshot", "PickColor", &[s(""), options(vec![])]);
    let request = r.map_err(|_| "this desktop offers no colour picker".to_string())?.first().map(|v| v.str().to_string()).unwrap_or_default();
    loop {
        let m = b.signal(120_000).map_err(said)?;
        if m.member == "Response" && m.path == request {
            let ok = m.body.first().and_then(|v| v.num()) == Some(0.0);
            return Ok(if ok { m.body.get(1).and_then(|r| r.get("color")).and_then(rgb) } else { None });
        }
    }
}
