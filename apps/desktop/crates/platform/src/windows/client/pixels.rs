//! The picture that is drawn on, and the rhythm of the screen.

use super::api::*;
use std::ffi::{CStr, c_void};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use sys::windows::{Handle, wide};

/// Memory that both the program and Windows can read.
pub struct Picture {
    pub dc: Handle,
    bitmap: Handle,
    before: Handle,
    px: *mut u32,
    pub size: (i32, i32),
}

impl Picture {
    pub fn new(size: (i32, i32)) -> Option<Picture> {
        let (w, h) = size;
        if w <= 0 || h <= 0 {
            return None;
        }
        // From the top down, which a height below nought stands for.
        let info = BitmapInfo { size: size_of::<BitmapInfo>() as u32, w, h: -h, planes: 1, bits: 32, rest: [0; 7] };
        let mut px = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(0);
            let bitmap = CreateDIBSection(dc, &info, 0, &mut px, 0, 0);
            if bitmap == 0 {
                DeleteDC(dc);
                return None;
            }
            Some(Picture { dc, bitmap, before: SelectObject(dc, bitmap), px, size })
        }
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.px, self.size.0 as usize * self.size.1 as usize) }
    }

    /// Only the picture itself, for someone else to delete.
    pub fn leave(mut self) -> Handle {
        unsafe { SelectObject(self.dc, self.before) };
        std::mem::take(&mut self.bitmap)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.before);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

/// Tells when the screen is ready for the next picture.
///
/// Windows 11 has a clock that ticks each time it puts the screen together,
/// however fast that is at the moment. Its ticks are only heard by who waits
/// for them, so a thread does that, and none is missed while a key or the
/// pointer is looked at. Before that there is only the time of the last one.
pub struct Rhythm {
    /// Rings at the next picture after `next`.
    pub tick: Handle,
    timer: Handle,
    clock: Option<Clock>,
    /// When it was last asked.
    last: Option<Instant>,
    /// Whether Windows was asked for the full speed of the screen.
    fast: bool,
}

type Wait = unsafe extern "system" fn(u32, *const Handle, u32) -> u32;
type Boost = unsafe extern "system" fn(i32) -> i32;

struct Clock {
    asked: Handle,
    boost: Option<Boost>,
}

/// The longest it waits for anything, should both the clock and a timer fail.
const NO_TICK: u32 = 100;
/// How much a missing tick counts against the clock, and when it is given up.
/// One in five may be missing, which a busy computer does too.
const MISSED: u32 = 4;
const GIVEN_UP: u32 = 40;

impl Clock {
    fn new(tick: Handle) -> Option<Clock> {
        let (wait, boost, asked) = unsafe {
            let from = LoadLibraryExW(wide("dcomp.dll").as_ptr(), 0, 0x800);
            let find = |name: &CStr| Some(GetProcAddress(from, name.as_ptr())).filter(|p| from != 0 && !p.is_null());
            let wait = std::mem::transmute::<*const c_void, Wait>(find(c"DCompositionWaitForCompositorClock")?);
            let boost = find(c"DCompositionBoostCompositorClock").map(|p| std::mem::transmute::<*const c_void, Boost>(p));
            (wait, boost, CreateEventW(null(), 0, 0, null()))
        };
        let run = move || {
            urgent();
            let timer = timer();
            let mut missed = 0;
            loop {
                unsafe {
                    WaitForMultipleObjects(1, &asked, 0, u32::MAX);
                    let (next, between) = to_next();
                    // Some graphics drivers, those of virtual machines above
                    // all, let ticks fall out. The timer stands in for them,
                    // a little late so that it doesn't come before a real one.
                    if missed < GIVEN_UP {
                        after(timer, next + between / 4);
                        // After the handles comes the clock. It says at once
                        // that the screen is off.
                        match wait(1, &timer, NO_TICK) {
                            1 => missed = missed.saturating_sub(1),
                            0 => missed += MISSED,
                            _ => _ = WaitForMultipleObjects(1, &timer, 0, NO_TICK),
                        }
                    } else {
                        after(timer, next);
                        WaitForMultipleObjects(1, &timer, 0, NO_TICK);
                    }
                    SetEvent(tick);
                }
            }
        };
        std::thread::Builder::new().name("clock".into()).stack_size(64 * 1024).spawn(run).ok()?;
        Some(Clock { asked, boost })
    }
}

impl Rhythm {
    pub fn new() -> Rhythm {
        Rhythm { tick: 0, timer: 0, clock: None, last: None, fast: false }
    }

    /// Ring when the screen is next drawn anew.
    pub fn next(&mut self) {
        if self.tick == 0 {
            self.tick = unsafe { CreateEventW(null(), 0, 0, null()) };
            self.clock = Clock::new(self.tick);
            if self.clock.is_none() {
                self.timer = timer();
                self.tick = self.timer;
            }
        }
        let Some(clock) = &self.clock else { return after(self.timer, to_next().0) };
        unsafe {
            ResetEvent(self.tick);
            SetEvent(clock.asked);
        }
        // One picture alone needs no speed.
        let moves = self.last.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(50));
        if moves && !self.fast {
            self.speed(true);
        }
    }

    /// Nothing moves for now.
    pub fn rest(&mut self) {
        if self.fast {
            self.speed(false);
        }
    }

    fn speed(&mut self, full: bool) {
        self.fast = full;
        if let Some(boost) = self.clock.as_ref().and_then(|c| c.boost) {
            unsafe { boost(full as i32) };
        }
    }
}

/// An exact one; the usual ones are up to 16 ms late.
fn timer() -> Handle {
    let exact = unsafe { CreateWaitableTimerExW(null(), null(), 2, 0x1f_0003) };
    if exact != 0 { exact } else { unsafe { CreateWaitableTimerExW(null(), null(), 0, 0x1f_0003) } }
}

/// Ring after this many parts of 100 nanoseconds.
fn after(timer: Handle, parts: i64) {
    // Less than nought is "from now".
    unsafe { SetWaitableTimer(timer, &-parts.max(1), 0, 0, 0, 0) };
}

/// How long until the screen is next drawn anew and the time between two
/// pictures, in parts of 100 nanoseconds.
fn to_next() -> (i64, i64) {
    // Packed without gaps; the time between two pictures is at 12 and the
    // last one at 28.
    let mut about = [0u32; 73];
    about[0] = 292;
    let (mut now, mut second) = (0i64, 1i64);
    let at = |a: &[u32; 73], i: usize| a[i / 4] as i64 | (a[i / 4 + 1] as i64) << 32;
    let ok = unsafe {
        QueryPerformanceCounter(&mut now);
        QueryPerformanceFrequency(&mut second);
        DwmGetCompositionTimingInfo(0, about.as_mut_ptr().cast()) >= 0
    };
    let (between, last) = if ok && at(&about, 12) > 0 { (at(&about, 12), at(&about, 28)) } else { (second / 60, now) };
    let parts = |of: i64| of * 10_000_000 / second;
    (parts(between - (now - last).rem_euclid(between)), parts(between))
}
