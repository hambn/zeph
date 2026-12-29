//! What plays, as Windows shows it beside its volume, with the buttons there.

use super::name;
use crate::windows::client::{act_on, api::{DispatchMessageW, Message}};
use engine::net;
use host::WindowAction;
use host::system::{Outcome, Player};
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::Mutex;
use std::ptr::null;
use std::time::{Duration, Instant};
use sys::call;
use sys::windows::{Com, Guid, Hstring, com};

const MANAGERS: Guid = Guid::new(0x2050c4ee_11a0_57de_aed7_c97c70338245);
const ASYNC: Guid = Guid::new(0x00000036_0000_0000_c000_000000000046);
const STREAM: Guid = Guid::new(0x0000000c_0000_0000_c000_000000000046);

/// Ten million of these are a second.
const SECOND: f64 = 1e7;

#[link(name = "shcore", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateStreamOverRandomAccessStream(from: *mut c_void, iid: *const Guid, out: *mut *mut c_void) -> i32;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn MsgWaitForMultipleObjects(n: u32, handles: *const isize, all: i32, ms: u32, wake: u32) -> u32;
    fn PeekMessageW(m: *mut Message, h: isize, from: u32, to: u32, take: u32) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetSystemTimeAsFileTime(out: *mut u64);
}

/// Wait for what was only begun. False when it failed or takes too long.
fn done(begun: &Com) -> bool {
    let Some(info) = begun.query(&ASYNC) else { return false };
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(700) {
        let mut state = 0;
        if call!(info, 7, &mut state => *mut i32) < 0 {
            return false;
        }
        match state {
            // Some of them ask back on this thread, by way of its messages.
            0 => unsafe {
                MsgWaitForMultipleObjects(0, null(), 0, 2, 0x04ff);
                let mut m = Message::default();
                while PeekMessageW(&mut m, 0, 0, 0, 1) != 0 {
                    DispatchMessageW(&m);
                }
            },
            s => return s == 1,
        }
    }
    call!(info, 9);
    false
}

/// What comes of it, once it is done.
fn result(begun: Option<Com>) -> Option<Com> {
    let begun = begun?;
    done(&begun).then(|| Com::out(|p| call!(begun, 8, p => *mut *mut c_void)))?
}

/// Whether the player did it.
fn agreed(begun: Option<Com>) -> bool {
    let mut yes = 0u8;
    begun.is_some_and(|b| done(&b) && call!(b, 8, &mut yes => *mut u8) >= 0 && yes != 0)
}

fn object(from: &Com, place: usize) -> Option<Com> {
    Com::out(|p| call!(from, place, p => *mut *mut c_void))
}

fn string(from: &Com, place: usize) -> String {
    Hstring::out(|p| call!(from, place, p => *mut *mut c_void)).unwrap_or_default()
}

fn time(from: &Com, place: usize) -> f64 {
    let mut t = 0i64;
    call!(from, place, &mut t => *mut i64);
    t as f64 / SECOND
}

fn yes(from: &Com, place: usize) -> bool {
    let mut b = 0u8;
    call!(from, place, &mut b => *mut u8) >= 0 && b != 0
}

/// Every program that told Windows what it plays, with its id.
fn sessions() -> Vec<(String, Com)> {
    com::begin();
    let all = || {
        let make = Com::factory("Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager", &MANAGERS)?;
        object(&result(object(&make, 6))?, 7)
    };
    let Some(list) = all() else { return Vec::new() };
    let mut n = 0u32;
    call!(list, 7, &mut n => *mut u32);
    (0..n).filter_map(|i| Com::out(|p| call!(list, 6, i => u32, p => *mut *mut c_void))).map(|s| (string(&s, 6), s)).collect()
}

pub fn players() -> Vec<Player> {
    let mut v: Vec<Player> = Vec::new();
    for (app, s) in sessions() {
        let (Some(info), about) = (object(&s, 9), result(object(&s, 7))) else { continue };
        let mut state = 0i32;
        call!(info, 7, &mut state => *mut i32);
        // Closed ones stay for a while.
        if state == 0 {
            continue;
        }
        let playing = state == 4;
        let text = |place| about.as_ref().map(|a| string(a, place)).unwrap_or_default();
        let mut p = Player { id: app.clone(), name: name::of_app(&app), entry: app, title: text(6), artist: text(9), album: text(10), playing, ..Player::default() };
        if p.artist.is_empty() {
            p.artist = text(8);
        }
        if let Some(a) = &about {
            p.genre = genres(a);
            p.art = cover(&p, a).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        }
        let mut kind = 0i32;
        if let Some(k) = object(&info, 8) {
            call!(k, 6, &mut kind => *mut i32);
        }
        p.role = ["", "music", "video"].get(kind as usize).copied().unwrap_or("").into();
        if let Some(t) = object(&s, 8) {
            let (from, to) = (time(&t, 6), time(&t, 7));
            p.length = (to - from).max(0.0);
            // It is said where it was at some moment, not where it is.
            let mut now = 0;
            unsafe { GetSystemTimeAsFileTime(&mut now) };
            let since = now as f64 / SECOND - time(&t, 11);
            let gone = if playing && (0.0..86400.0).contains(&since) { since } else { 0.0 };
            p.at = (time(&t, 10) - from + gone).clamp(0.0, p.length);
        }
        if let Some(c) = object(&info, 6) {
            p.can = (yes(&c, 12), yes(&c, 13), yes(&c, 20) && p.length > 0.0);
        }
        v.push(p);
    }
    v.sort_by_key(|p| (!p.playing, p.title.is_empty()));
    v
}

fn genres(about: &Com) -> String {
    let Some(list) = object(about, 12) else { return String::new() };
    let mut n = 0u32;
    call!(list, 7, &mut n => *mut u32);
    let one = |i| Hstring::out(|p| call!(list, 6, i => u32, p => *mut *mut c_void));
    (0..n.min(8)).filter_map(one).collect::<Vec<_>>().join(", ")
}

/// The covers of what plays. Some send the new one a moment after the title, so
/// the first ones are looked at again. A paused player may be asleep and never answer.
fn cover(p: &Player, about: &Com) -> Option<PathBuf> {
    static KNOWN: Mutex<Option<HashMap<String, (String, u32, Option<PathBuf>)>>> = Mutex::new(None);
    let what = format!("{}\n{}\n{}", p.title, p.artist, p.album);
    let old = KNOWN.lock().unwrap().get_or_insert_default().get(&p.id).filter(|k| k.0 == what).cloned();
    if let Some((_, looks, f)) = &old && (*looks >= 3 || !p.playing) && f.as_ref().is_none_or(|f| f.is_file()) {
        return f.clone();
    }
    let file = object(about, 15).and_then(|c| read(&c)).and_then(|d| net::keep_picture(&d));
    KNOWN.lock().unwrap().get_or_insert_default().insert(p.id.clone(), (what, old.map_or(1, |o| o.1 + 1), file.clone()));
    file
}

fn read(from: &Com) -> Option<Vec<u8>> {
    let open = result(object(from, 6))?;
    let s = Com::out(|p| unsafe { CreateStreamOverRandomAccessStream(open.raw(), &STREAM, p) })?;
    let (mut all, mut part) = (Vec::new(), vec![0u8; 64 << 10]);
    loop {
        let mut n = 0u32;
        let ok = call!(s, 3, part.as_mut_ptr() => *mut u8, part.len() as u32 => u32, &mut n => *mut u32) >= 0;
        if !ok || n == 0 || all.len() > 16 << 20 {
            break;
        }
        all.extend_from_slice(&part[..n as usize]);
    }
    (!all.is_empty()).then_some(all)
}

pub fn media(id: &str, what: &str) -> Outcome {
    if what == "Raise" {
        return if act_on(id, WindowAction::Activate) || engine::apps::run(format!("shell:AppsFolder\\{id}"), String::new(), String::new(), "").is_ok() { Ok(()) } else { Err("it has no window to show".into()) };
    }
    let (_, s) = sessions().into_iter().find(|s| s.0 == id).ok_or("it does not play any more")?;
    let ok = match what {
        "PlayPause" => agreed(object(&s, 20)),
        "Next" => agreed(object(&s, 16)),
        "Previous" => agreed(object(&s, 17)),
        "Back" | "Forward" => {
            let t = object(&s, 8).ok_or("it does not say how far it is")?;
            let now = players().into_iter().find(|p| p.id == id).map_or(0.0, |p| p.at) + time(&t, 6);
            let to = (now + if what == "Back" { -10.0 } else { 10.0 }).clamp(time(&t, 6), time(&t, 7));
            agreed(Com::out(|p| call!(s, 24, (to * SECOND) as i64 => i64, p => *mut *mut c_void)))
        }
        _ => return Err("it cannot do that".into()),
    };
    if ok { Ok(()) } else { Err(format!("{} did not listen", name::of_app(id))) }
}
