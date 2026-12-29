//! The picture that is drawn on, and the rhythm of the screen.

use super::api::*;
use std::ptr::{null, null_mut};
use sys::windows::Handle;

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
pub struct Rhythm(pub Handle);

impl Rhythm {
    pub fn new() -> Rhythm {
        // An exact one; the usual ones are up to 16 ms late.
        let exact = unsafe { CreateWaitableTimerExW(null(), null(), 2, 0x1f_0003) };
        Rhythm(if exact != 0 { exact } else { unsafe { CreateWaitableTimerExW(null(), null(), 0, 0x1f_0003) } })
    }

    /// Ring when the screen is next drawn anew.
    pub fn next(&self) {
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
        // In parts of 100 nanoseconds, and less than nought for "from now".
        let left = between - (now - last).rem_euclid(between);
        let due = -(left * 10_000_000 / second).max(1);
        unsafe { SetWaitableTimer(self.0, &due, 0, 0, 0, 0) };
    }
}
