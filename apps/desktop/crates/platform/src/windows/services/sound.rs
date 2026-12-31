//! How loud each program is, as in the volume mixer, and playing and speaking.

use super::name;
use host::system::{AudioSource, AudioSourceKind, Outcome, Stream};
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};
use sys::call;
use sys::windows::registry::{self, Root};
use sys::windows::{Com, Guid, com, wide};

const DEVICES: Guid = Guid::new(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const DEVICES_AS: Guid = Guid::new(0xa95664d2_9614_4f35_a746_de8db63617e6);
const MANAGER: Guid = Guid::new(0x77aa99a0_1bd6_484f_8bc7_2c654c9a9b6f);
const SESSION: Guid = Guid::new(0xbfb7ff88_7239_4fc9_8fa2_07c950be9c6d);
const VOLUME: Guid = Guid::new(0x87ce5498_68d6_44e5_9215_6da47ef883d8);
const VOICE: Guid = Guid::new(0x96749377_3391_11d2_9ee3_00c04f797396);
const VOICE_AS: Guid = Guid::new(0x6c44df74_72b9_4992_a1ec_ef996e0422d4);
const TOKEN: Guid = Guid::new(0xef411752_3736_4cb4_9c8c_8ef4ccb58efe);
const TOKEN_AS: Guid = Guid::new(0x14056589_e16c_11d2_bb90_00c04f8ee6c0);

#[link(name = "winmm", kind = "raw-dylib")]
unsafe extern "system" {
    fn mciSendStringW(order: *const u16, out: *mut u16, len: u32, tell: isize) -> u32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ResolveLocaleName(name: *const u16, out: *mut u16, len: i32) -> i32;
    fn LocaleNameToLCID(name: *const u16, flags: u32) -> u32;
}

/// What every program does on the devices of one direction: its process, and
/// its session. 0 sends sound out, 1 takes it in.
fn sessions(way: u32) -> Vec<(u32, Com)> {
    let mut v = Vec::new();
    let Some(all) = Com::create(&DEVICES, &DEVICES_AS) else { return v };
    let Some(list) = Com::out(|p| call!(all, 3, way => u32, 1 => u32, p => *mut *mut c_void)) else { return v };
    let mut n = 0u32;
    call!(list, 3, &mut n => *mut u32);
    for d in (0..n).filter_map(|i| Com::out(|p| call!(list, 4, i => u32, p => *mut *mut c_void))) {
        let manager = Com::out(|p| call!(d, 3, &MANAGER => *const Guid, 0x17 => u32, null() => *const c_void, p => *mut *mut c_void));
        let Some(of) = manager.and_then(|m| Com::out(|p| call!(m, 5, p => *mut *mut c_void))) else { continue };
        let mut n = 0i32;
        call!(of, 3, &mut n => *mut i32);
        for i in 0..n {
            let Some(s) = Com::out(|p| call!(of, 4, i => i32, p => *mut *mut c_void)).and_then(|s| s.query(&SESSION)) else { continue };
            let mut pid = 0u32;
            // Windows' own sounds belong to no program.
            if call!(s, 14, &mut pid => *mut u32) >= 0 && pid != 0 && pid != std::process::id() {
                v.push((pid, s));
            }
        }
    }
    v
}

fn streams(way: u32) -> Vec<Stream> {
    let mut v: Vec<Stream> = Vec::new();
    for (pid, s) in sessions(way) {
        let (mut state, mut volume, mut muted) = (0i32, 1f32, 0i32);
        call!(s, 3, &mut state => *mut i32);
        if state == 2 {
            continue;
        }
        if let Some(l) = s.query(&VOLUME) {
            call!(l, 4, &mut volume => *mut f32);
            call!(l, 6, &mut muted => *mut i32);
        }
        let idle = state != 1;
        // One program often has several.
        if let Some(o) = v.iter_mut().find(|o| o.index == pid) {
            o.idle &= idle;
            continue;
        }
        let Some((name, binary)) = name::of_process(pid) else { continue };
        v.push(Stream { index: pid, name, binary, volume: f64::from(volume), muted: muted != 0, idle, ..Stream::default() });
    }
    // What is heard comes before what is quiet, of the same program too.
    v.sort_by_key(|s| s.idle);
    v
}

pub fn ask() -> (Vec<Stream>, Vec<Stream>) {
    com::begin();
    (streams(0), streams(1))
}

/// Change how loud one program is: `Louder`, `Quieter` or `Mute`.
pub fn turn(stream: u32, now: f64, what: &str) -> Outcome {
    com::begin();
    let mut any = false;
    for l in sessions(0).iter().filter(|s| s.0 == stream).filter_map(|s| s.1.query(&VOLUME)) {
        any |= if what == "Mute" {
            let mut muted = 0i32;
            call!(l, 6, &mut muted => *mut i32);
            call!(l, 5, i32::from(muted == 0) => i32, null() => *const Guid)
        } else {
            let to = (now + if what == "Louder" { 0.1 } else { -0.1 }).clamp(0.0, 1.0);
            call!(l, 3, to as f32 => f32, null() => *const Guid)
        } >= 0;
    }
    if any { Ok(()) } else { Err("it makes no sound any more".into()) }
}

/// Play a sound file to its end.
pub fn play(file: &Path) -> Outcome {
    let send = |t: String| unsafe { mciSendStringW(wide(&t).as_ptr(), null_mut(), 0, 0) } == 0;
    // Its name may have no ending, so what reads it is said as well.
    let path = engine::dirs::native(&engine::dirs::text(file));
    if !send(format!("open \"{path}\" type mpegvideo alias zeph")) {
        return Err("Windows could not play it".into());
    }
    let ok = send("play zeph wait".into());
    send("close zeph".into());
    if ok { Ok(()) } else { Err("Windows could not play it".into()) }
}

/// The voices that Windows has: those of its settings, and the older ones.
const VOICES: [&str; 2] = ["SOFTWARE\\Microsoft\\Speech_OneCore\\Voices\\Tokens", "SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens"];

/// The voice for a language, by its number: one of the same country first.
fn voice(language: u32) -> Option<String> {
    let all = VOICES.iter().flat_map(|v| registry::keys(Root::Machine, v).into_iter().map(move |k| format!("{v}\\{k}")));
    let speaks = |k: &str| {
        let t = registry::string(Root::Machine, &format!("{k}\\Attributes"), "Language").unwrap_or_default();
        t.split(';').filter_map(|l| u32::from_str_radix(l.trim(), 16).ok()).collect::<Vec<_>>()
    };
    let all: Vec<(String, Vec<u32>)> = all.map(|k| { let l = speaks(&k); (k, l) }).collect();
    let near = |l: &u32| l & 0x3ff == language & 0x3ff;
    all.iter().find(|v| v.1.contains(&language)).or_else(|| all.iter().find(|v| v.1.iter().any(near))).map(|v| v.0.clone())
}

pub fn speaks() -> bool {
    VOICES.iter().any(|v| !registry::keys(Root::Machine, v).is_empty())
}

pub fn speak(language: &str, text: &str) -> Outcome {
    com::begin();
    let mut full = [0u16; 85];
    let number = unsafe {
        ResolveLocaleName(wide(language).as_ptr(), full.as_mut_ptr(), 85);
        LocaleNameToLCID(full.as_ptr(), 0)
    };
    let id = voice(number).ok_or("Windows has no voice for this language. Its settings can add one, under Speech")?;
    let id = wide(&format!("HKEY_LOCAL_MACHINE\\{id}"));
    let say = || {
        let token = Com::create(&TOKEN, &TOKEN_AS)?;
        let v = Com::create(&VOICE, &VOICE_AS)?;
        let ok = call!(token, 15, null() => *const u16, id.as_ptr() => *const u16, 0 => i32) >= 0
            && call!(v, 18, token.raw() => *mut c_void) >= 0
            // Never taken for markup.
            && call!(v, 20, wide(text).as_ptr() => *const u16, 0x10 => u32, null_mut() => *mut u32) >= 0;
        ok.then_some(())
    };
    say().ok_or_else(|| "Windows could not read it aloud".into())
}

pub fn audio_sources() -> Vec<AudioSource> {
    let mut out = vec![
        AudioSource {
            id: "mic:default".into(),
            name: "Microphone".into(),
            detail: "Default microphone input".into(),
            kind: AudioSourceKind::Mic,
            stream_index: None,
            device: None,
        },
        AudioSource {
            id: "system".into(),
            name: "System sound".into(),
            detail: "Desktop audio output".into(),
            kind: AudioSourceKind::System,
            stream_index: None,
            device: None,
        },
        AudioSource {
            id: "all".into(),
            name: "Everything".into(),
            detail: "Microphone + System sound".into(),
            kind: AudioSourceKind::All,
            stream_index: None,
            device: None,
        },
    ];
    let (playing, _) = ask();
    for s in playing {
        out.push(AudioSource {
            id: format!("app:{}", s.index),
            name: s.name,
            detail: if !s.binary.is_empty() { s.binary } else { "Application audio".into() },
            kind: AudioSourceKind::App,
            stream_index: Some(s.index),
            device: None,
        });
    }
    out
}

pub fn type_text(text: &str) -> Outcome {
    if text.is_empty() {
        return Ok(());
    }
    use crate::windows::client::api::{Input, SendInput};
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    let mut events = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        events.push(Input { kind: INPUT_KEYBOARD, scan: unit, flags: KEYEVENTF_UNICODE, ..Input::default() });
        events.push(Input { kind: INPUT_KEYBOARD, scan: unit, flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP, ..Input::default() });
    }
    let sent = unsafe { SendInput(events.len() as u32, events.as_ptr(), std::mem::size_of::<Input>() as i32) };
    if sent > 0 { Ok(()) } else { Err("Could not inject text into active window".into()) }
}
