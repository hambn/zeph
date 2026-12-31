//! The interface without a desktop: keys come from the command line and
//! frames go to picture files. For looking at it and timing it.

use crate::desk;
use crate::item::Mode;
use crate::launcher::{App, view};
use host::{Clip, Cursor, Event, Frame, Host, Key, Mods, Part, Place, Shape, Sticker, Window, WindowAction};
use paint::picture::Picture;
use std::time::{Duration, Instant};

pub struct Paper {
    px: Vec<u32>,
    /// Whether something was painted on them.
    kept: bool,
    /// How wide, in pixels.
    w: usize,
    scale: f32,
    pub glass: Vec<Shape>,
    /// What painting everything anew gave, to see that nothing was missed.
    check: Option<Vec<u32>>,
    /// How many frames were not right.
    wrong: usize,
    pub copied: Option<Clip>,
    /// What goes along with the pointer, and where that is.
    sticker: Option<Sticker>,
    at: (f32, f32),
}

impl Paper {
    fn new(scale: f32, check: bool) -> Paper {
        Paper { px: Vec::new(), kept: false, w: 0, scale, glass: Vec::new(), check: check.then(Vec::new), wrong: 0, copied: None, sticker: None, at: (0.0, 0.0) }
    }

    /// Paint all of it on something else, which has to give the same.
    fn compare(&mut self, paint: &mut dyn FnMut(Frame)) {
        let (w, h) = (self.w, self.px.len() / self.w);
        let mut whole = vec![0; self.px.len()];
        paint(Frame { px: &mut whole, w, h, scale: self.scale, kept: false });
        self.wrong += differ("stale", w, (0..whole.len()).filter(|&i| self.px[i] != whole[i]));
        self.check = Some(whole);
    }
}

/// Say where, and give one if there is anything.
fn differ(how: &str, w: usize, at: impl Iterator<Item = usize>) -> usize {
    let (mut n, mut r) = (0, [usize::MAX, usize::MAX, 0, 0]);
    for i in at {
        n += 1;
        r = [r[0].min(i % w), r[1].min(i / w), r[2].max(i % w), r[3].max(i / w)];
    }
    if n > 0 {
        println!("{how}: {n} pixels in {r:?}");
    }
    (n > 0) as usize
}

impl Host for Paper {
    fn show(&mut self, w: u32, h: u32, _: Shape, _: Place, _: Option<&str>) {
        self.w = (w as f32 * self.scale) as usize;
        self.px = vec![0; self.w * (h as f32 * self.scale) as usize];
        self.kept = false;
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

    fn draw(&mut self, glass: &[Shape], paint: &mut dyn FnMut(Frame) -> Vec<Part>) {
        self.glass = glass.to_vec();
        let (w, h) = (self.w, self.px.len() / self.w);
        let parts = paint(Frame { px: &mut self.px, w, h, scale: self.scale, kept: std::mem::replace(&mut self.kept, true) });
        // Nothing may differ from the frame before outside of what was told.
        let Some(before) = self.check.as_ref().filter(|b| b.len() == self.px.len()) else { return };
        let told = |i: usize| parts.iter().any(|p| (p[0]..p[2]).contains(&((i % w) as i32)) && (p[1]..p[3]).contains(&((i / w) as i32)));
        self.wrong += differ("not told", w, (0..self.px.len()).filter(|&i| self.px[i] != before[i] && !told(i)));
    }

    fn cursor(&mut self, _: Cursor) {}
    fn copy(&mut self, c: &Clip) {
        self.copied = Some(c.clone());
    }

    fn drag(&mut self, files: &[String], picture: Sticker) -> bool {
        println!("drags {files:?}");
        self.sticker = Some(picture);
        true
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
    let (down, up) = (Event::Press(host::Button::Left), Event::Release(host::Button::Left));
    match s {
        "down" => return vec![down],
        "up" => return vec![up],
        "drop" => return vec![Event::Dragged(true)],
        _ => {}
    }
    if let Some(with) = s.strip_suffix("click").filter(|w| w.is_empty() || w.ends_with('+')) {
        let held = Mods { ctrl: with.contains("Ctrl"), shift: with.contains("Shift"), ..Mods::default() };
        return vec![Event::Mods(held), down, up, Event::Mods(Mods::default())];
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
    // Let go again, as hands do.
    vec![press(k, last.chars().next().unwrap_or(' ').to_ascii_lowercase(), m), Event::Mods(Mods::default())]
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
    let check = args.iter().position(|a| a == "--check").map(|i| args.remove(i)).is_some();
    let Some(out) = args.first().cloned() else { return eprintln!("usage: zeph render OUT.png KEYS…") };
    let t = Instant::now();
    let Some(fonts) = paint::text::Fonts::load(None) else { return eprintln!("no font found") };
    let mut h = Paper::new(scale, check);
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
        // Closed, by itself if it was not, and opened again.
        if k == "again" {
            a.put_aside();
            a.close();
            a.open(Mode::Home, &mut h);
            frame(&mut a, &mut h);
            continue;
        }
        for e in keys(k) {
            if let Event::Move(x, y) = e {
                h.at = (x, y);
            }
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

fn frame(a: &mut App, h: &mut Paper) {
    a.step();
    let g = view::glass(a);
    h.draw(&g, &mut |f| view::draw(a, f));
    if h.check.is_none() {
        return;
    }
    if a.kit.pics.more {
        // Painting again would show icons that this frame had no time for.
        h.check = Some(h.px.clone());
        return;
    }
    let kept = std::mem::take(&mut a.kit.painted);
    h.compare(&mut |f| _ = view::draw(a, f));
    a.kit.painted = kept;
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
            if h.check.is_some() {
                let kept = std::mem::take(&mut a.kit.painted);
                h.compare(&mut |f| _ = view::draw(a, f));
                a.kit.painted = kept;
            }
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
        if let Some(s) = &p.sticker {
            let (x, y) = ((p.at.0 * p.scale) as usize, (p.at.1 * p.scale) as usize);
            for (row, line) in s.px.chunks(s.w).enumerate().take(h.saturating_sub(y)) {
                for (o, s) in c.px[(y + row) * w..][..w].iter_mut().skip(x).zip(line) {
                    *o = paint::canvas::over(*o, *s);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run alone: process memory includes the test harness and offscreen surface.
    #[test]
    #[ignore = "measure in isolation with --test-threads=1 --nocapture"]
    fn launcher_open_close_budget() {
        desk::pretend();
        let Some(fonts)=paint::text::Fonts::load(None) else{return};
        let mut h=Paper::new(1.,false);
        let mut a=App::new(fonts,std::sync::Arc::new(||{}));
        let memory=||desk::system().figures(std::process::id() as i32).map(|f|f.memory).unwrap_or_default();
        let mut first=0;
        for round in 0..10 {
            h.show(view::SURFACE.0,view::SURFACE.1,view::FULL,Place::default(),None);
            a.open(Mode::Home,&mut h);
            frame(&mut a,&mut h);
            let open=memory();
            assert_eq!(crate::models::hub().bytes(),0);
            a.close();h.px=Vec::new();sys::trim_memory();
            let closed=memory();
            println!("cycle {round} open={open} closed={closed}");
            if round==0 {first=closed;}
            assert!(closed<=first+4*1024*1024,"retained over 4 MiB across open/close cycles");
            assert!(a.tools.stt.session.is_none());
            assert_eq!(crate::run::worker::active_workers(),[0,0]);
        }
    }

    /// Only what changed is painted, and that must look as if all of it was.
    #[test]
    fn nothing_of_an_older_frame_stays() {
        let Some(fonts) = paint::text::Fonts::load(None) else { return };
        let mut h = Paper::new(1.0, true);
        let mut a = App::new(fonts, std::sync::Arc::new(|| {}));
        h.show(view::SURFACE.0, view::SURFACE.1, view::FULL, Place::default(), None);
        a.open(Mode::Home, &mut h);
        for step in ["Down", "\"12*7\"", "Ctrl+K", "Down", "Esc", "at:300,300", "wheel:3", "Backspace"] {
            for e in keys(step) {
                a.handle(e, &mut h);
                // While it moves, and once it is there.
                for _ in 0..8 {
                    frame(&mut a, &mut h);
                    std::thread::sleep(Duration::from_millis(6));
                }
            }
        }
        assert_eq!(h.wrong, 0);
    }
}
