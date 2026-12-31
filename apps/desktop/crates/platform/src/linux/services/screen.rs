//! How bright the screen is, and a colour from it.

use super::power::LOGIN;
use super::said;
use crate::linux::bus::{Bus, V, options, s};
use crate::linux::desktops;
use host::system::{Capture, Outcome};
use std::process::{Command, Stdio};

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

/// Capture the current screen as PNG bytes.
pub fn capture_screen() -> Outcome<Option<Capture>> {
    // 1. Wayland wlroots (Hyprland, Sway, niri): grim outputs PNG directly to stdout.
    if let Ok(out) = Command::new("grim").args(["-t", "png", "-"]).stdin(Stdio::null()).stderr(Stdio::null()).output()
        && out.status.success()
        && !out.stdout.is_empty()
    {
        return Ok(Some(Capture::Encoded(out.stdout)));
    }

    let tmp = std::env::temp_dir().join(format!("zeph-capture-{}.png", std::process::id()));
    let tmp_str = tmp.to_string_lossy().into_owned();
    let read_tmp = || -> Option<Vec<u8>> {
        let data = std::fs::read(&tmp).ok().filter(|b| !b.is_empty());
        let _ = std::fs::remove_file(&tmp);
        data
    };

    // 2. KDE Plasma Spectacle (background, no notification, fullscreen).
    if Command::new("spectacle").args(["-b", "-n", "-f", "-o", &tmp_str]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
        if let Some(b) = read_tmp() {
            return Ok(Some(Capture::Encoded(b)));
        }
    }

    // 3. XDG Desktop Portal Screenshot (works on Plasma, GNOME and others).
    if let Ok(res) = portal_screenshot() {
        return Ok(res.map(Capture::Encoded));
    }

    // 4. Fallback CLI tools for GNOME / X11.
    for (bin, args) in [("gnome-screenshot", &["-f", tmp_str.as_str()][..]), ("scrot", &[tmp_str.as_str()][..])] {
        if Command::new(bin).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
            if let Some(b) = read_tmp() {
                return Ok(Some(Capture::Encoded(b)));
            }
        }
    }

    let _ = std::fs::remove_file(&tmp);
    Err("could not capture the screen (no portal, grim, spectacle, or screenshot tool responded)".into())
}

fn portal_screenshot() -> Outcome<Option<Vec<u8>>> {
    let mut b = Bus::session().map_err(said)?;
    b.listen("type='signal',interface='org.freedesktop.portal.Request',member='Response'").map_err(said)?;
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    let opts = options(vec![("interactive", V::Bool(false)), ("modal", V::Bool(false))]);
    let r = b.call(PORTAL, "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Screenshot", "Screenshot", &[s(""), opts]);
    let request = r.map_err(|_| "this desktop offers no screenshot portal".to_string())?.first().map(|v| v.str().to_string()).unwrap_or_default();
    loop {
        let m = b.signal(30_000).map_err(said)?;
        if m.member == "Response" && m.path == request {
            let ok = m.body.first().and_then(|v| v.num()) == Some(0.0);
            if !ok {
                return Ok(None);
            }
            let Some(uri) = m.body.get(1).and_then(|r| r.get("uri")).map(|v| v.str().to_string()) else {
                return Err("the screenshot portal returned no image".into());
            };
            let path = decode_file_uri(&uri);
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            if path.starts_with("/tmp/") {
                let _ = std::fs::remove_file(&path);
            }
            return Ok(Some(bytes));
        }
    }
}

fn decode_file_uri(uri: &str) -> String {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let mut out = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(hex) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|s| u8::from_str_radix(s, 16).ok()) {
                out.push(hex);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
