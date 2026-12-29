//! Keys that work anywhere. Windows gives a program every key that nobody has
//! yet. Those that it or another program has, and the Windows key alone, take
//! looking at each key before anyone else does: that only goes on while such
//! a key is chosen, or while one is being recorded.

use super::api::*;
use super::desk::{self, desk, hidden};
use super::door::{self, Door};
use super::input::{letter, special};
use host::keys::{self, Code};
use host::{Event, Key, Mods};
use std::sync::{Mutex, MutexGuard, mpsc};
use sys::windows::Handle;

/// What a key set off: the number Windows calls it by, and what it says to
/// the door.
struct Held {
    door: Handle,
    /// Those that Windows tells of by itself.
    given: Vec<String>,
    /// Those that are looked for.
    looked_for: Vec<(Code, String)>,
}

/// What was pressed since the last time nothing was.
struct Chord {
    most: Mods,
    /// Nothing but keys that are held.
    clean: bool,
    /// Keys nobody else heard go down, so nobody should hear them come up.
    kept: Vec<u32>,
}

const FREE: Mods = Mods { ctrl: false, shift: false, alt: false, logo: false };
static HELD: Mutex<Held> = Mutex::new(Held { door: 0, given: Vec::new(), looked_for: Vec::new() });
static CHORD: Mutex<Chord> = Mutex::new(Chord { most: FREE, clean: false, kept: Vec::new() });
/// The thread that looks at every key, while there is a reason to.
static LOOKS: Mutex<Option<u32>> = Mutex::new(None);
/// The window that every key goes to while one is recorded, and what is held.
static RECORDS: Mutex<Option<(Handle, Mods)>> = Mutex::new(None);

/// After how many milliseconds of use to begin looking at the keys anew.
const RENEW: u32 = 20_000;

/// How our own key presses are told from those of people.
const OURS: usize = 0x5a45_5048;
/// A key that no keyboard has.
const NO_KEY: u16 = 0xe8;

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A key as it is called here, by the number Windows has for it.
fn called(key: u32) -> Option<(Key, char)> {
    special(key).map(|k| (k, '\0')).or_else(|| Some(letter(key)).filter(|c| *c != '\0').map(|c| (Key::Char(c), c)))
}

fn code(key: u32, m: Mods) -> Option<Code> {
    called(key).and_then(|(k, l)| keys::code(k, l, m))
}

/// The number of a key, and of what is held with it.
fn number(c: Code) -> Option<(u32, u32)> {
    let (with, key) = keys::split(c);
    // The marks beside the letters before those of the number pad.
    let n = (0xba..=0xe2).chain(0x08..=0xb9).find(|n| code(*n, FREE) == Some(key))?;
    let held = [(keys::ALT, 1), (keys::CTRL, 2), (keys::SHIFT, 4), (keys::META, 8)];
    Some((n, held.iter().filter(|h| with & h.0 != 0).map(|h| h.1).sum()))
}

/// Whether some program other than this one has a key, or Windows itself.
pub fn is_taken(c: Code) -> bool {
    let Some((key, with)) = number(c) else { return false };
    unsafe {
        let free = RegisterHotKey(0, 0x3fff, with, key) != 0;
        if free {
            UnregisterHotKey(0, 0x3fff);
        }
        !free
    }
}

/// Have these keys, and no others, say something to a door.
pub fn hold(to: &Door, wanted: Vec<(Code, String)>) {
    let looked_for = desk::ask(|| {
        let mut held = lock(&HELD);
        for n in 0..held.given.len() {
            unsafe { UnregisterHotKey(hidden(), n as i32) };
        }
        held.door = to.handle();
        held.given.clear();
        held.looked_for.clear();
        for (c, says) in wanted {
            let given = number(c).is_some_and(|(key, with)| unsafe { RegisterHotKey(hidden(), held.given.len() as i32, with | 0x4000, key) != 0 });
            if given { held.given.push(says) } else { held.looked_for.push((c, says)) }
        }
        !held.looked_for.is_empty()
    });
    look(looked_for || lock(&RECORDS).is_some());
}

/// Windows tells of a key.
pub(super) fn pressed(n: usize) {
    let held = lock(&HELD);
    if let Some(says) = held.given.get(n) {
        door::say(held.door, says);
    }
}

/// Send every key to this window, or no longer.
pub(super) fn record(to: Option<Handle>) {
    let mut now = lock(&RECORDS);
    if now.map(|r| r.0) == to {
        return;
    }
    *now = to.map(|h| (h, FREE));
    drop(now);
    look(to.is_some() || !lock(&HELD).looked_for.is_empty());
}

/// Begin or stop looking at every key.
fn look(on: bool) {
    let mut thread = lock(&LOOKS);
    match (*thread, on) {
        (None, true) => {
            let (tx, rx) = mpsc::channel();
            // Windows waits for this one at every key, so it does nothing else.
            let run = move || unsafe {
                urgent();
                let mut h = SetWindowsHookExW(13, each, program(), 0);
                let _ = tx.send((h != 0).then(|| GetCurrentThreadId()));
                let mut m = Message::default();
                // Windows drops one that was once too slow, as after a sleep,
                // and tells nobody. So it is put there anew from time to time.
                SetTimer(0, 0, RENEW, 0);
                let mut last = last_input();
                while h != 0 && GetMessageW(&mut m, 0, 0, 0) > 0 {
                    if m.what == 0x113 && last != last_input() {
                        last = last_input();
                        let new = SetWindowsHookExW(13, each, program(), 0);
                        if new != 0 {
                            UnhookWindowsHookEx(h);
                            h = new;
                        }
                    }
                }
                UnhookWindowsHookEx(h);
            };
            if std::thread::Builder::new().name("keys".into()).stack_size(128 * 1024).spawn(run).is_ok() {
                *thread = rx.recv().ok().flatten();
            }
        }
        (Some(id), false) => {
            unsafe { PostThreadMessageW(id, 0x12, 0, 0) };
            *thread = None;
            lock(&CHORD).kept.clear();
        }
        _ => {}
    }
}

/// When something was last pressed or moved, by the clock of Windows.
fn last_input() -> u32 {
    let mut about = [8u32, 0];
    unsafe { GetLastInputInfo(&mut about) };
    about[1]
}

unsafe extern "system" fn each(n: i32, w: usize, l: isize) -> isize {
    if n == 0 {
        let k = unsafe { &*(l as *const Pressed) };
        let down = matches!(w, 0x100 | 0x104);
        if k.extra != OURS && (recorded(k.key, down).unwrap_or_else(|| set_off(k.key, down))) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(0, n, w, l) }
}

/// The place of a key among those that are held with others.
pub(super) fn part(m: &mut Mods, key: u32) -> Option<&mut bool> {
    Some(match key {
        0x10 | 0xa0 | 0xa1 => &mut m.shift,
        0x11 | 0xa2 | 0xa3 => &mut m.ctrl,
        0x12 | 0xa4 | 0xa5 => &mut m.alt,
        0x5b | 0x5c => &mut m.logo,
        _ => return None,
    })
}

fn is_down(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// What is held at this very moment, whoever has the keyboard.
pub(super) fn held_now() -> Mods {
    Mods { ctrl: is_down(0x11), shift: is_down(0x10), alt: is_down(0x12), logo: is_down(0x5b) || is_down(0x5c) }
}

/// Give a key to the window that records, if there is one in front. Says
/// whether nobody else gets it.
fn recorded(key: u32, down: bool) -> Option<bool> {
    let mut records = lock(&RECORDS);
    let (to, held) = records.as_mut()?;
    if unsafe { GetForegroundWindow() } != *to {
        return None;
    }
    let kept = &mut lock(&CHORD).kept;
    if down && !kept.contains(&key) {
        kept.push(key);
    } else if !down {
        match kept.iter().position(|k| *k == key) {
            Some(i) => _ = kept.swap_remove(i),
            None => return Some(false),
        }
    }
    let before = *held;
    if let Some(p) = part(held, key) {
        *p = down;
        if before != *held {
            desk().mods = *held;
            desk::tell(Event::Mods(*held));
        }
    } else if let Some((k, l)) = called(key).filter(|_| down) {
        desk::tell(Event::Key { key: k, letter: l, mods: *held });
    }
    Some(true)
}

/// See whether a key is one that is looked for, and say so. Says whether
/// nobody else gets it.
fn set_off(key: u32, down: bool) -> bool {
    let held = lock(&HELD);
    let mut chord = lock(&CHORD);
    let says = |c: Option<Code>| c.and_then(|c| held.looked_for.iter().find(|x| x.0 == c));
    if part(&mut FREE.clone(), key).is_some() {
        if down {
            // One that is held says so again and again.
            if is_down(key as i32) {
                return false;
            }
            if held_now() == FREE {
                (chord.most, chord.clean) = (FREE, true);
            }
            if let Some(p) = part(&mut chord.most, key) {
                *p = true;
            }
            return false;
        }
        let Some((_, says)) = says(keys::held(chord.most)).filter(|_| chord.clean) else { return false };
        chord.clean = false;
        door::say(held.door, says);
        if chord.most.logo || chord.most.alt {
            // With another key in between it opens no menu when it comes up.
            press(&[(NO_KEY, 0), (NO_KEY, 2), (key as u16, if matches!(key, 0x5b | 0x5c | 0xa3 | 0xa5) { 3 } else { 2 })]);
            return true;
        }
        return false;
    }
    if !down {
        let i = chord.kept.iter().position(|k| *k == key);
        return i.map(|i| chord.kept.swap_remove(i)).is_some();
    }
    chord.clean = false;
    // It is held on, whatever was let go beside it.
    if chord.kept.contains(&key) {
        return true;
    }
    let with = held_now();
    let Some((_, says)) = says(code(key, with)) else { return false };
    chord.kept.push(key);
    door::say(held.door, says);
    if with.logo || with.alt {
        press(&[(NO_KEY, 0), (NO_KEY, 2)]);
    }
    true
}

/// Press keys, or let them go, as a keyboard would.
fn press(keys: &[(u16, u32)]) {
    let v: Vec<Input> = keys.iter().map(|k| Input { kind: 1, key: k.0, flags: k.1, extra: OURS, ..Input::default() }).collect();
    unsafe { SendInput(v.len() as u32, v.as_ptr(), size_of::<Input>() as i32) };
}

type Hook = unsafe extern "system" fn(i32, usize, isize) -> isize;

#[repr(C)]
struct Pressed {
    key: u32,
    scan: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetLastInputInfo(out: *mut [u32; 2]) -> i32;
    fn RegisterHotKey(h: Handle, id: i32, with: u32, key: u32) -> i32;
    fn UnregisterHotKey(h: Handle, id: i32) -> i32;
    fn SetWindowsHookExW(kind: i32, f: Hook, program: Handle, thread: u32) -> Handle;
    fn UnhookWindowsHookEx(h: Handle) -> i32;
    fn CallNextHookEx(h: Handle, n: i32, w: usize, l: isize) -> isize;
    fn PostThreadMessageW(thread: u32, what: u32, w: usize, l: isize) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_number_of_a_key() {
        assert_eq!(number(keys::META | 0x20), Some((0x20, 8)));
        assert_eq!(number(keys::ALT | 0x0100_0031), Some((0x71, 1)));
        assert_eq!(number(keys::CTRL | keys::SHIFT | 'K' as Code), Some((0x4b, 6)));
        assert_eq!(number(keys::META_ALONE), None);
        assert_eq!(code(0x44, Mods { logo: true, ..FREE }), Some(keys::META | 'D' as Code));
    }
}
