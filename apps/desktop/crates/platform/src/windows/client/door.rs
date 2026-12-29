//! How the processes of Zeph find each other: each waits behind a window that
//! is never seen, and messages go there.

use super::api::*;
use super::desk::{self, HIDDEN_CLASS};
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use sys::windows::{Handle, Owned, wide};

/// The parent of windows that only take messages.
const NOWHERE: Handle = -3;
/// The kinds of messages: something to do, a question, and its answer.
const COMMAND: usize = 0x5a01;
const QUESTION: usize = 0x5a02;

struct Behind {
    h: Handle,
    heard: Vec<String>,
    asking: Vec<Handle>,
}

static DOORS: Mutex<Vec<Behind>> = Mutex::new(Vec::new());

fn doors() -> MutexGuard<'static, Vec<Behind>> {
    DOORS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A place others can send to by its name. It goes when this does.
pub struct Door(Handle);

impl Door {
    pub fn open(name: &str) -> Result<Door, String> {
        desk::start()?;
        let h = desk::ask(|| desk::window(HIDDEN_CLASS, name, 0, 0, Rect::default(), NOWHERE));
        if h == 0 {
            return Err(format!("cannot listen as {name}"));
        }
        doors().push(Behind { h, heard: Vec::new(), asking: Vec::new() });
        Ok(Door(h))
    }

    pub(super) fn handle(&self) -> Handle {
        self.0
    }

    /// The commands that came since the last time.
    pub fn heard(&self) -> Vec<String> {
        doors().iter_mut().find(|d| d.h == self.0).map(|d| std::mem::take(&mut d.heard)).unwrap_or_default()
    }

    /// Give this to everyone who asked.
    pub fn answer(&self, text: impl Fn() -> String) {
        let asking = doors().iter_mut().find(|d| d.h == self.0).map(|d| std::mem::take(&mut d.asking)).unwrap_or_default();
        for h in asking {
            hand(h, COMMAND, 0, &text());
        }
    }

    pub fn shut(&self) {
        doors().retain(|d| d.h != self.0);
        desk::ask(|| unsafe { DestroyWindow(self.0) });
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shut();
    }
}

/// Put a command down at a door of this process.
pub(super) fn say(at: Handle, command: &str) {
    if let Some(d) = doors().iter_mut().find(|d| d.h == at) {
        d.heard.push(command.into());
    }
    desk::wake();
}

pub(super) fn is(h: Handle) -> bool {
    doors().iter().any(|d| d.h == h)
}

pub(super) fn message(h: Handle, what: u32, w: usize, l: isize) -> Option<isize> {
    if what != 0x4a {
        return None;
    }
    let p = unsafe { &*(l as *const Parcel) };
    let bytes = if p.data.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p.data.cast::<u8>(), p.len as usize) } };
    let text = String::from_utf8_lossy(bytes).into_owned();
    if let Some(d) = doors().iter_mut().find(|d| d.h == h) {
        match p.kind {
            COMMAND => d.heard.push(text),
            QUESTION => d.asking.push(w as Handle),
            _ => return Some(0),
        }
    }
    desk::wake();
    Some(1)
}

fn find(name: &str) -> Handle {
    unsafe { FindWindowExW(NOWHERE, 0, wide(HIDDEN_CLASS).as_ptr(), wide(name).as_ptr()) }
}

fn hand(to: Handle, kind: usize, from: Handle, text: &str) -> bool {
    let p = Parcel { kind, len: text.len() as u32, data: text.as_ptr().cast::<c_void>() };
    let (mut pid, mut answer) = (0, 0);
    unsafe {
        // Whoever gets it may come to the front, as this one could.
        GetWindowThreadProcessId(to, &mut pid);
        AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(to, 0x4a, from as usize, &raw const p as isize, 2, 2000, &mut answer) != 0 && answer == 1
    }
}

/// Send a command to who listens by this name; whether anyone does.
pub fn send(name: &str, command: &str) -> bool {
    let to = find(name);
    to != 0 && hand(to, COMMAND, 0, command)
}

/// Whether anyone listens by this name.
pub fn waits(name: &str) -> bool {
    find(name) != 0
}

/// Have who listens by this name end, and wait until its process is gone: its
/// file cannot be replaced before.
pub fn end(name: &str) {
    let h = find(name);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    if h == 0 || pid == std::process::id() {
        return;
    }
    let process = Owned::new(unsafe { OpenProcess(0x10_0000, 0, pid) });
    if hand(h, COMMAND, 0, "quit") && let Some(p) = process {
        unsafe { WaitForMultipleObjects(1, &p.0, 0, 5000) };
    }
}

/// Ask who listens by this name, and wait a little for what it says.
pub fn told(name: &str) -> Option<String> {
    let to = find(name);
    if to == 0 {
        return None;
    }
    let back = Door::open(&format!("Zeph.Asks.{}", std::process::id())).ok()?;
    if !hand(to, QUESTION, back.0, "") {
        return None;
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        if let Some(t) = back.heard().pop() {
            return Some(t);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}
