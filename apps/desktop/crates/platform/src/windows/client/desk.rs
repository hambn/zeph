//! The thread that owns every window here. It takes in what Windows has to
//! say and puts it down for the program, which looks when it has time: so keys
//! never wait for a picture, and a window that is being pulled is still drawn.

use super::api::*;
use super::{clipboard, door, frame, glass, input, keys, panel, windows};
use host::{Cursor, Event, Mods, Shape};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};
use sys::windows::{Handle, com, wide};

const ASK: u32 = 0x8001;

/// What the thread of the windows and the program both know.
pub struct Desk {
    pub out: Vec<Event>,
    pub face: Option<Face>,
    pub cursor: Cursor,
    pub mods: Mods,
    /// What was held already as the keyboard came, and still is: the rest of
    /// the shortcut that opened this, or a key whose end nobody was told of.
    /// Whoever types then means to write.
    pub old: Mods,
    /// Whether a key was pressed since then, and not only one held on.
    pub began: bool,
    /// The key that text is about to come from.
    pub letter: char,
    /// The first half of a character that takes two.
    pub half: u16,
    pub no_pictures: bool,
}

/// The window that shows: the panel of the launcher, or the app's own.
pub struct Face {
    pub h: Handle,
    /// The one below it that is made of glass.
    pub glass: Handle,
    /// Whether it is a window like any other.
    pub window: bool,
    pub scale: f32,
    pub at: (i32, i32),
    /// In pixels of the screen.
    pub size: (i32, i32),
    /// Nothing of the last picture is on it any more.
    pub fresh: bool,
    /// Where there is glass; clicks beside it belong to others.
    pub shapes: Vec<Shape>,
    /// Whether the pointer is over it.
    pub inside: bool,
    pub min: (u32, u32),
    /// The button that fills the screen, for the choices Windows offers there.
    pub maximize: Shape,
    pub maximized: bool,
}

static DESK: Mutex<Desk> = Mutex::new(Desk { out: Vec::new(), face: None, cursor: Cursor::Arrow, mods: Mods { ctrl: false, shift: false, alt: false, logo: false }, old: Mods { ctrl: false, shift: false, alt: false, logo: false }, began: false, letter: '\0', half: 0, no_pictures: false });
/// The window that is never seen, for what belongs to no other.
static HIDDEN: AtomicIsize = AtomicIsize::new(0);
/// Set when there is something new for the program.
static NEWS: AtomicIsize = AtomicIsize::new(0);
static THREAD: AtomicU32 = AtomicU32::new(0);
/// What the shell calls its messages about windows.
static SHELL: AtomicU32 = AtomicU32::new(0);

/// Never call Windows while holding this: it may ask something back.
pub fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn news() -> Handle {
    NEWS.load(Ordering::Acquire)
}

pub fn wake() {
    unsafe { SetEvent(news()) };
}

pub fn hidden() -> Handle {
    HIDDEN.load(Ordering::Acquire)
}

pub fn tell(e: Event) {
    let mut d = desk();
    match (d.out.last_mut(), e) {
        // Only the latest position and size matter.
        (Some(l @ Event::Move(..)), e @ Event::Move(..)) => *l = e,
        (Some(l @ Event::Resized { .. }), e @ Event::Resized { .. }) => *l = e,
        (_, e) => d.out.push(e),
    }
    drop(d);
    wake();
}

/// Begin the thread. Asking again does nothing.
pub fn start() -> Result<(), String> {
    if hidden() != 0 {
        return Ok(());
    }
    NEWS.store(unsafe { CreateEventW(null(), 0, 0, null()) }, Ordering::Release);
    let (tx, rx) = mpsc::channel();
    let run = move || {
        // Every screen has a scale of its own, and sizes here are true pixels.
        unsafe { SetProcessDpiAwarenessContext(-4) };
        com::begin();
        THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
        for name in [HIDDEN_CLASS, PANEL_CLASS, GLASS_CLASS, WINDOW_CLASS] {
            class(name);
        }
        let h = window(HIDDEN_CLASS, "Zeph", 0x80, 0x8000_0000, Rect::default(), 0);
        HIDDEN.store(h, Ordering::Release);
        SHELL.store(unsafe { RegisterWindowMessageW(wide("SHELLHOOK").as_ptr()) }, Ordering::Release);
        let _ = tx.send(h != 0);
        let mut m = Message::default();
        while unsafe { GetMessageW(&mut m, 0, 0, 0) } > 0 {
            unsafe { DispatchMessageW(&m) };
        }
    };
    std::thread::Builder::new().name("windows".into()).stack_size(256 * 1024).spawn(run).map_err(|e| e.to_string())?;
    match rx.recv() {
        Ok(true) => Ok(()),
        _ => Err("Windows gave it no window".into()),
    }
}

/// Have the thread of the windows do this, and wait for it.
pub fn ask<R>(f: impl FnOnce() -> R) -> R {
    if unsafe { GetCurrentThreadId() } == THREAD.load(Ordering::Acquire) {
        return f();
    }
    let mut f = Some(f);
    let mut result = None;
    let mut run = || result = f.take().map(|f| f());
    let task: &mut dyn FnMut() = &mut run;
    unsafe { SendMessageW(hidden(), ASK, 0, &raw const task as isize) };
    result.expect("the thread of the windows is there as long as the program")
}

pub const HIDDEN_CLASS: &str = "Zeph.Hidden";
pub const PANEL_CLASS: &str = "Zeph.Panel";
pub const GLASS_CLASS: &str = "Zeph.Glass";
pub const WINDOW_CLASS: &str = "Zeph.Window";

fn class(name: &str) {
    let name = wide(name);
    let icon = |size| unsafe { LoadImageW(program(), 1, 1, GetSystemMetrics(size), GetSystemMetrics(size), 0x8000) };
    let c = Class { size: size_of::<Class>() as u32, style: 0, procedure, extra: [0; 2], program: program(), icon: icon(11), cursor: 0, back: 0, menu: null(), name: name.as_ptr(), small_icon: icon(49) };
    unsafe { RegisterClassExW(&c) };
}

/// A new window. Only the thread that keeps them calls this.
pub fn window(class: &str, title: &str, extra: u32, style: u32, r: Rect, parent: Handle) -> Handle {
    let (class, title) = (wide(class), wide(title));
    unsafe { CreateWindowExW(extra, class.as_ptr(), title.as_ptr(), style, r.left, r.top, r.wide(), r.high(), parent, 0, program(), null_mut()) }
}

unsafe extern "system" fn procedure(h: Handle, what: u32, w: usize, l: isize) -> isize {
    if what == ASK {
        let task = unsafe { &mut *(l as *mut &mut dyn FnMut()) };
        task();
        return 0;
    }
    answer(h, what, w, l).unwrap_or_else(|| unsafe { DefWindowProcW(h, what, w, l) })
}

/// What a window here says to a message, or nothing for what all of them say.
fn answer(h: Handle, what: u32, w: usize, l: isize) -> Option<isize> {
    if door::is(h) {
        return door::message(h, what, w, l);
    }
    if h == hidden() {
        if what == SHELL.load(Ordering::Acquire) {
            windows::changed(w);
        }
        match what {
            0x312 => keys::pressed(w),
            0x113 => windows::settled(),
            // Whatever drew the glass began anew, and knows nothing of it.
            0x31e => glass::forget(),
            _ => {}
        }
        return clipboard::message(what);
    }
    let window = {
        let d = desk();
        let f = d.face.as_ref().filter(|f| f.h == h)?;
        f.window
    };
    if what == 0x113 && w == panel::AGAIN {
        panel::again(h);
        return Some(0);
    }
    let special = if window { frame::message(h, what, w, l) } else { panel::message(h, what, w, l) };
    special.or_else(|| input::message(h, what, w, l, window))
}
