//! Drives the launcher inside a private KWin (`kwin_wayland --virtual` with
//! permission checks off): a wallpaper, keys, the pointer and screenshots.
//! For tests; never point it at a desktop someone is using.
//!
//! `drive STEP…` where a step is `wall:FILE`, `key:Ctrl+K`, `type:TEXT`,
//! `move:X,Y`, `click`, `wait:MS`, `shot:FILE` or `sh:COMMAND`.

use platform::linux::bus::{Bus, V, options};
use platform::linux::wire::Wire;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

fn main() {
    let mut w = Wire::connect().expect("a compositor");
    let mut globals = Vec::new();
    let reg = w.id();
    w.req(1, 1).u(reg);
    pump(&mut w, 300, |_, id, op, mut a| {
        if id == reg && op == 0 {
            globals.push((a.u(), a.s(), a.u()));
        }
    });
    let bind = |w: &mut Wire, iface: &str, v: u32| {
        let (n, _, have) = globals.iter().find(|g| g.1 == iface).unwrap_or_else(|| panic!("no {iface}")).clone();
        let id = w.id();
        w.req(reg, 0).u(n).s(iface).u(v.min(have)).u(id);
        id
    };
    let (comp, shm, layers) = (bind(&mut w, "wl_compositor", 4), bind(&mut w, "wl_shm", 1), bind(&mut w, "zwlr_layer_shell_v1", 4));
    let fake = bind(&mut w, "org_kde_kwin_fake_input", 5);
    w.req(fake, 0).s("test").s("test");
    for step in std::env::args().skip(1) {
        let (verb, arg) = step.split_once(':').unwrap_or((&step, ""));
        match verb {
            "wall" => wall(&mut w, comp, shm, layers, arg),
            "move" => {
                let (x, y) = arg.split_once(',').unwrap();
                w.req(fake, 9).fixed(x.parse().unwrap()).fixed(y.parse().unwrap());
            }
            "click" | "rclick" => {
                let b = if verb == "click" { 0x110 } else { 0x111 };
                w.req(fake, 2).u(b).u(1);
                w.req(fake, 2).u(b).u(0);
            }
            "down" | "up" => drop(w.req(fake, 2).u(0x110).u((verb == "down") as u32)),
            "scroll" => drop(w.req(fake, 3).u(0).fixed(arg.parse().unwrap())),
            "key" => key(&mut w, fake, arg),
            "type" => {
                for c in arg.chars() {
                    key(&mut w, fake, &c.to_string());
                    pump(&mut w, 25, |_, _, _, _| {});
                }
            }
            "wait" => pump(&mut w, arg.parse().unwrap(), |_, _, _, _| {}),
            "shot" => {
                let _ = w.flush();
                shot(arg);
            }
            "sh" => {
                let _ = w.flush();
                let _ = std::process::Command::new("sh").args(["-c", arg]).status();
            }
            _ => panic!("unknown step {step}"),
        }
        let _ = w.flush();
    }
}

fn pump(w: &mut Wire, ms: u64, mut f: impl FnMut(&mut Wire, u32, u16, platform::linux::wire::Args)) {
    let end = Instant::now() + Duration::from_millis(ms);
    loop {
        w.flush().expect("the compositor");
        while let Some((id, op, a)) = w.next() {
            if id == 1 && op == 0 {
                let mut a = a;
                panic!("refused: {} {} {}", a.u(), a.u(), a.s());
            }
            f(w, id, op, a);
        }
        let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
        if left == 0 {
            return;
        }
        if sys::wait(&[(w.fd(), false)], Some(left))[0] {
            w.fill().expect("the compositor");
        }
    }
}

fn wall(w: &mut Wire, comp: u32, shm: u32, layers: u32, file: &str) {
    let p = paint::Picture::decode(&std::fs::read(file).unwrap(), 1920).unwrap();
    let p = p.resized(1920, 1080);
    let len = 1920 * 1080 * 4;
    let fd = sys::shared_memory(len).unwrap();
    sys::Map::fd(fd.as_raw_fd(), len, true).unwrap().pixels().copy_from_slice(&p.px);
    let (surface, role, pool, buffer) = (w.id(), w.id(), w.id(), w.id());
    w.req(comp, 0).u(surface);
    w.req(layers, 0).u(role).u(surface).u(0).u(0).s("wall");
    w.req(role, 0).u(1920).u(1080);
    w.req(role, 2).i(-1);
    w.req(surface, 6);
    w.req(shm, 0).u(pool).fd(fd).i(len as i32);
    w.req(pool, 0).u(buffer).i(0).i(1920).i(1080).i(1920 * 4).u(0);
    pump(w, 300, |w, id, op, mut a| {
        if id == role && op == 0 {
            w.req(role, 6).u(a.u());
            w.req(surface, 1).u(buffer).i(0).i(0);
            w.req(surface, 9).i(0).i(0).i(1920).i(1080);
            w.req(surface, 6);
        }
    });
}

fn key(w: &mut Wire, fake: u32, keys: &str) {
    let plain = "\u{1}1234567890-=\u{8}\tqwertyuiop[]\n\u{1}asdfghjkl;'`\u{1}\\zxcvbnm,./";
    let upper = "\u{1}!@#$%^&*()_+\u{1}\u{1}QWERTYUIOP{}\u{1}\u{1}ASDFGHJKL:\"~\u{1}|ZXCVBNM<>?";
    let mut codes = Vec::new();
    let parts: Vec<&str> = if keys.chars().count() == 1 { vec![keys] } else { keys.split('+').collect() };
    for k in parts {
        let c = match k {
            "Ctrl" => 29,
            "Shift" => 42,
            "Alt" => 56,
            "Meta" => 125,
            "F2" => 60,
            "Esc" => 1,
            "Enter" => 28,
            "Tab" => 15,
            "Backspace" => 14,
            "Space" | " " => 57,
            "Up" => 103,
            "Down" => 108,
            "Left" => 105,
            "Right" => 106,
            "Home" => 102,
            "End" => 107,
            "Delete" => 111,
            "F1" => 59,
            "F10" => 68,
            k => {
                let c = k.chars().next().unwrap();
                let c = if keys.contains("Ctrl+") || keys.contains("Alt+") || keys.contains("Meta+") { c.to_ascii_lowercase() } else { c };
                match plain.chars().position(|p| p == c) {
                    Some(i) => i as u32 + 1,
                    None => {
                        codes.push(42);
                        upper.chars().position(|p| p == c).expect("a key for it") as u32 + 1
                    }
                }
            }
        };
        codes.push(c);
    }
    for c in &codes {
        w.req(fake, 10).u(*c).u(1);
    }
    for c in codes.iter().rev() {
        w.req(fake, 10).u(*c).u(0);
    }
}

fn shot(file: &str) {
    let mut b = Bus::session().unwrap();
    let (r, out) = sys::pipe().unwrap();
    let read = std::thread::spawn(move || {
        let mut v = Vec::new();
        std::fs::File::from(r).read_to_end(&mut v).unwrap();
        v
    });
    let m = b
        .call_with("org.kde.KWin.ScreenShot2", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2", "CaptureWorkspace", &[options(vec![("include-cursor", V::Bool(true)), ("hide-caller-windows", V::Bool(false))]), V::Fd(0)], &[out.as_raw_fd()], 5000)
        .unwrap();
    drop(out);
    let n = |k: &str| m.body[0].get(k).and_then(|v| v.num()).unwrap() as usize;
    let (iw, ih, stride) = (n("width"), n("height"), n("stride"));
    // QImage's formats 16 to 18 are RGBA, the lower ones ARGB.
    let rgba = n("format") >= 16;
    let order = |c: &[u8]| if rgba { (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32 } else { u32::from_le_bytes(c.try_into().unwrap()) };
    let d = read.join().unwrap();
    let px: Vec<u32> = (0..ih).flat_map(|y| d[y * stride..][..iw * 4].chunks(4).map(|c| 0xff00_0000 | order(c))).collect();
    std::fs::write(file, paint::png::encode(iw, ih, &px)).unwrap();
}
