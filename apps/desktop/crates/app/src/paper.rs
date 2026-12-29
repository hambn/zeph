//! The interface without a desktop: keys come from the command line and
//! frames go to picture files. For looking at it and timing it.

use crate::desk;
use crate::item::Mode;
use crate::launcher::{App, view};
use host::{Clip, Cursor, Event, Frame, Host, Key, Mods, Place, Shape, Window, WindowAction};
use paint::picture::Picture;
use std::time::{Duration, Instant};

pub struct Paper {
    px: Vec<u32>,
    /// How wide, in pixels.
    w: usize,
    scale: f32,
    pub glass: Vec<Shape>,
    pub copied: Option<Clip>,
}

impl Host for Paper {
    fn show(&mut self, w: u32, h: u32, _: Shape, _: Place, _: Option<&str>) {
        self.w = (w as f32 * self.scale) as usize;
        self.px = vec![0; self.w * (h as f32 * self.scale) as usize];
    }

    fn hide(&mut self) {}
    fn visible(&self) -> bool {
        true
    }

    fn blurs(&self) -> bool {
        true
    }

    fn ready(&self) -> bool {
        true
    }

    fn draw(&mut self, glass: &[Shape], paint: &mut dyn FnMut(Frame)) {
        self.glass = glass.to_vec();
        let (w, h) = (self.w, self.px.len() / self.w);
        paint(Frame { px: &mut self.px, w, h, scale: self.scale });
    }

    fn cursor(&mut self, _: Cursor) {}
    fn copy(&mut self, c: &Clip) {
        self.copied = Some(c.clone());
    }

    fn windows(&self) -> Vec<Window> {
        let w = |id: &str, title: &str, app: &str, active| Window { id: id.into(), title: title.into(), app: app.into(), active, ..Window::default() };
        vec![w("1", "Downloads — Dolphin", "org.kde.dolphin", true), w("2", "Rust documentation — Mozilla Firefox", "firefox", false), w("3", "~ : zsh — Konsole", "org.kde.konsole", false)]
    }

    fn window(&mut self, _: &str, _: WindowAction) {}
    fn focus_token(&mut self) -> Option<String> {
        None
    }

    fn events(&mut self, _: Option<u32>, _: &mut Vec<Event>) {}
}

/// "Ctrl+K", "Down", or text in quotes to type.
fn keys(s: &str) -> Vec<Event> {
    let press = |key, letter, mods| Event::Key { key, letter, mods };
    if let Some(t) = s.strip_prefix('"') {
        return t.trim_end_matches('"').chars().map(|c| press(Key::Char(c), c.to_ascii_lowercase(), Mods::default())).collect();
    }
    if let Some((x, y)) = s.strip_prefix("at:").and_then(|p| p.split_once(',')) {
        let (x, y): (f32, f32) = (x.parse().unwrap_or(0.0), y.parse().unwrap_or(0.0));
        return vec![Event::Move(x - 1.0, y), Event::Move(x, y)];
    }
    if s == "click" {
        return vec![Event::Press(host::Button::Left), Event::Release(host::Button::Left)];
    }
    if s == "rclick" {
        return vec![Event::Press(host::Button::Right), Event::Release(host::Button::Right)];
    }
    if let Some(n) = s.strip_prefix("wheel:") {
        return vec![Event::Scroll { dx: 0.0, dy: n.parse().unwrap_or(0.0), smooth: false }];
    }
    let mut m = Mods::default();
    let mut last = "";
    for p in s.split('+') {
        match p {
            "Ctrl" => m.ctrl = true,
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            p => last = p,
        }
    }
    let k = match last {
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Esc" => Key::Escape,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Delete" => Key::Delete,
        "Backspace" => Key::Backspace,
        "Space" => Key::Char(' '),
        "End" => Key::End,
        "Home" => Key::Home,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "F1" => Key::F(1),
        "F10" => Key::F(10),
        l => Key::Char(l.chars().next().unwrap_or(' ').to_ascii_lowercase()),
    };
    vec![press(k, last.chars().next().unwrap_or(' ').to_ascii_lowercase(), m)]
}

/// `render OUT.png [--scale N] [--back PICTURE] KEYS… [now]`, or with `--time`, how
/// long each step took.
pub fn main(args: &[String]) {
    desk::pretend();
    let mut args = args.to_vec();
    let mut flag = |n: &str| args.iter().position(|a| a == n).map(|i| args.drain(i..i + 2).nth(1).unwrap());
    let scale = flag("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let back = flag("--back");
    let page = flag("--settings");
    let time = args.iter().position(|a| a == "--time").map(|i| args.remove(i)).is_some();
    let Some(out) = args.first().cloned() else { return eprintln!("usage: zeph render OUT.png KEYS…") };
    let t = Instant::now();
    let Some(fonts) = paint::text::Fonts::load(None) else { return eprintln!("no font found") };
    let mut h = Paper { px: Vec::new(), w: 0, scale, glass: Vec::new(), copied: None };
    if let Some(page) = page {
        settings(fonts, &mut h, &page, &args[1..]);
        return keep(&h, &out, back.as_deref());
    }
    let mut a = App::new(fonts, std::sync::Arc::new(|| {}));
    a.warm();
    let ms = |t: Instant| t.elapsed().as_secs_f32() * 1000.0;
    if time {
        println!("start        {:6.2} ms", ms(t));
    }
    let t = Instant::now();
    h.show(view::SURFACE.0, view::SURFACE.1, view::FULL, Place::default(), None);
    a.open(Mode::Home, &mut h);
    let frame = |a: &mut App, h: &mut Paper| {
        a.step();
        let g = view::glass(a);
        h.draw(&g, &mut |f| view::draw(a, f));
    };
    frame(&mut a, &mut h);
    if time {
        println!("open         {:6.2} ms", ms(t));
    }
    for k in &args[1..] {
        if let Some(n) = k.strip_prefix("wait:") {
            let end = Instant::now() + Duration::from_millis(n.parse().unwrap_or(0));
            while Instant::now() < end {
                a.finish();
                std::thread::sleep(Duration::from_millis(4));
                frame(&mut a, &mut h);
            }
            continue;
        }
        if k == "now" {
            continue;
        }
        for e in keys(k) {
            let t = Instant::now();
            a.handle(e, &mut h);
            let handled = ms(t);
            let t = Instant::now();
            frame(&mut a, &mut h);
            if time {
                println!("{k:12} {handled:6.2} ms, drawn in {:6.2} ms", ms(t));
            }
        }
    }
    // Let everything arrive and settle, unless told to stop as it is.
    let rest = if args.last().is_some_and(|k| k == "now") { 0 } else { 500 };
    let end = Instant::now() + Duration::from_millis(rest);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(8));
        a.finish();
        frame(&mut a, &mut h);
    }
    if a.want_hide {
        println!("closed");
    }
    if let Some(c) = &h.copied {
        println!("copied {c:?}");
    }
    keep(&h, &out, back.as_deref());
}

fn keep(h: &Paper, out: &str, back: Option<&str>) {
    let picture = compose(h, h.w, h.px.len() / h.w, back);
    let _ = std::fs::write(out, paint::png::encode(picture.w, picture.h, &picture.px));
}

/// The same for the settings window: `render OUT.png --settings PAGE KEYS…`.
fn settings(fonts: paint::text::Fonts, h: &mut Paper, page: &str, args: &[String]) {
    use crate::control::{ControlApp, view};
    let mut a = ControlApp::new(fonts, std::sync::Arc::new(|| {}));
    a.set_blurs(true);
    a.go_named(page);
    h.show(view::SURFACE.0, view::SURFACE.1, view::FULL, Place::default(), None);
    let mut rest = |a: &mut ControlApp, ms: u64, size: Option<(u32, u32)>| {
        if let Some((w, t)) = size {
            h.show(w, t, view::FULL, Place::default(), None);
        }
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            a.finish();
            a.idle();
            a.step();
            h.draw(&view::glass(a), &mut |f| view::draw(a, f));
            if Instant::now() >= end {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
    };
    rest(&mut a, 0, None);
    for k in args.iter().filter(|k| *k != "now") {
        // "size:800x600", or "full:1920x1080" for a window that fills.
        let size = [("size:", false), ("full:", true)].into_iter().find_map(|(word, full)| Some((k.strip_prefix(word)?.split_once('x')?, full)));
        if let Some(((w, t), full)) = size {
            let (w, t) = (w.parse().unwrap_or(920), t.parse().unwrap_or(660));
            a.resized(w, t, full, full);
            let edge = if full { (0, 0) } else { (80, 72) };
            rest(&mut a, 0, Some((w + edge.0, t + edge.1)));
            continue;
        }
        match k.strip_prefix("wait:") {
            Some(n) => rest(&mut a, n.parse().unwrap_or(0), None),
            None => {
                for e in keys(k) {
                    a.handle(e);
                    rest(&mut a, 0, None);
                }
            }
        }
    }
    rest(&mut a, if args.last().is_some_and(|k| k == "now") { 0 } else { 400 }, None);
    if a.want_close {
        println!("closed");
    }
}

/// The desktop behind, blurred where there is glass, as a compositor would.
fn compose(p: &Paper, w: usize, h: usize, back: Option<&str>) -> Picture {
    let photo = back.and_then(|b| std::fs::read(b).ok()).and_then(|d| Picture::decode(&d, w.max(h)));
    let mut out = match photo {
        Some(b) => {
            let k = (w as f32 / b.w as f32).max(h as f32 / b.h as f32);
            let b = b.resized((b.w as f32 * k).ceil() as usize, (b.h as f32 * k).ceil() as usize);
            let (ox, oy) = ((b.w - w) / 2, (b.h - h) / 2);
            let mut o = Picture::new(w, h);
            for y in 0..h {
                o.px[y * w..y * w + w].copy_from_slice(&b.px[(y + oy) * b.w + ox..][..w]);
            }
            o
        }
        None => {
            let mut o = Picture::new(w, h);
            o.px.fill(0xff30465e);
            o
        }
    };
    {
        let small = out.resized(w / 24, h / 24).resized(w, h);
        let c = paint::canvas::Canvas::new(&mut out.px, w, h, p.scale);
        for g in &p.glass {
            let mut m = Picture::new(w, h);
            let mut mc = paint::canvas::Canvas::new(&mut m.px, w, h, p.scale);
            mc.fill_exact(paint::canvas::rect(g.x, g.y, g.w, g.h), g.radius, paint::canvas::Color::WHITE);
            for (i, v) in m.px.iter().enumerate() {
                if v >> 24 > 0 {
                    c.px[i] = small.px[i];
                }
            }
        }
        for (o, s) in c.px.iter_mut().zip(&p.px) {
            *o = paint::canvas::over(*o, *s);
        }
    }
    out
}
