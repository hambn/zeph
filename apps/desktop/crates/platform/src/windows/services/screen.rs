//! How bright the screens are, and what is on them.

use crate::windows::client::{Picture, api::*};
use host::system::{Capture, Outcome};
use std::ptr::{null, null_mut};
use sys::windows::{Handle, Owned, wide};

#[repr(C)]
struct Physical {
    h: Handle,
    name: [u16; 128],
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn EnumDisplayMonitors(dc: Handle, clip: *const Rect, f: unsafe extern "system" fn(Handle, Handle, *const Rect, isize) -> i32, l: isize) -> i32;
    fn PrintWindow(h: Handle, dc: Handle, how: u32) -> i32;
    fn GetWindowRect(h: Handle, r: *mut Rect) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn BitBlt(dst: Handle, x: i32, y: i32, w: i32, h: i32, src: Handle, sx: i32, sy: i32, rop: u32) -> i32;
}

#[link(name = "dxva2", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(m: Handle, n: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(m: Handle, n: u32, out: *mut Physical) -> i32;
    fn DestroyPhysicalMonitor(h: Handle) -> i32;
    fn GetMonitorBrightness(h: Handle, least: *mut u32, now: *mut u32, most: *mut u32) -> i32;
    fn SetMonitorBrightness(h: Handle, to: u32) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const u8, how: u32, flags: u32, like: Handle) -> Handle;
    fn DeviceIoControl(h: Handle, what: u32, data: *const u8, len: u32, out: *mut u8, out_len: u32, got: *mut u32, later: *mut u8) -> i32;
}

/// Every screen that can, to this many hundredths.
pub fn brightness(percent: u32) -> Outcome {
    let percent = percent.min(100);
    let built_in = panel(percent);
    let mut all: Vec<Handle> = Vec::new();
    unsafe extern "system" fn one(m: Handle, _: Handle, _: *const Rect, l: isize) -> i32 {
        unsafe { (*(l as *mut Vec<Handle>)).push(m) };
        1
    }
    unsafe { EnumDisplayMonitors(0, null(), one, &raw mut all as isize) };
    let own = all.into_iter().filter(|m| monitor(*m, percent)).count();
    if built_in || own > 0 || by_management(percent) { Ok(()) } else { Err("no screen here lets programs change it".into()) }
}

/// The screen of a laptop.
fn panel(percent: u32) -> bool {
    let Some(h) = Owned::new(unsafe { CreateFileW(wide("\\\\.\\LCD").as_ptr(), 0xc000_0000, 3, null(), 3, 0, 0) }) else { return false };
    let (mut levels, mut got) = ([0u8; 256], 0);
    if unsafe { DeviceIoControl(h.0, 0x23_0494, null(), 0, levels.as_mut_ptr(), 256, &mut got, null_mut()) } == 0 || got == 0 {
        return false;
    }
    // The nearest one it has, plugged in or not.
    let level = levels[..got as usize].iter().copied().min_by_key(|l| u32::from(*l).abs_diff(percent)).unwrap_or(100);
    let set = [3, level, level];
    unsafe { DeviceIoControl(h.0, 0x23_049c, set.as_ptr(), 3, null_mut(), 0, &mut got, null_mut()) != 0 }
}

/// The screen of a laptop whose driver only listens to Windows' management.
fn by_management(percent: u32) -> bool {
    let line = format!("(Get-WmiObject -Namespace root/wmi -Class WmiMonitorBrightnessMethods -ErrorAction Stop).WmiSetBrightness(1, {percent})");
    let mut c = std::process::Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", &line]).stdin(std::process::Stdio::null());
    sys::windowless(&mut c).output().is_ok_and(|o| o.status.success())
}

/// One on a cable, which is asked over that cable.
fn monitor(m: Handle, percent: u32) -> bool {
    let mut n = 0;
    unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) };
    let mut v: Vec<Physical> = (0..n).map(|_| Physical { h: 0, name: [0; 128] }).collect();
    if n == 0 || unsafe { GetPhysicalMonitorsFromHMONITOR(m, n, v.as_mut_ptr()) } == 0 {
        return false;
    }
    let mut any = false;
    for p in v {
        let (mut least, mut now, mut most) = (0, 0, 0);
        unsafe {
            if GetMonitorBrightness(p.h, &mut least, &mut now, &mut most) != 0 && most > least {
                any |= SetMonitorBrightness(p.h, least + (most - least) * percent / 100) != 0;
            }
            DestroyPhysicalMonitor(p.h);
        }
    }
    any
}

/// A window's picture: width, height, pixels. One that is minimized has none.
pub fn preview(window: &str) -> Option<(usize, usize, Vec<u32>)> {
    let h: Handle = window.parse().ok()?;
    let (mut all, mut seen) = (Rect::default(), Rect::default());
    unsafe {
        if IsIconic(h) != 0 || GetWindowRect(h, &mut all) == 0 {
            return None;
        }
        // Around what is seen there are edges to pull at.
        if DwmGetWindowAttribute(h, 9, (&raw mut seen).cast(), 16) < 0 {
            seen = all;
        }
    }
    let mut p = Picture::new((all.wide(), all.high()))?;
    if unsafe { PrintWindow(h, p.dc, 2) } == 0 {
        return None;
    }
    unsafe { GdiFlush() };
    let (left, top) = ((seen.left - all.left).max(0) as usize, (seen.top - all.top).max(0) as usize);
    let (w, h) = ((seen.wide().max(0) as usize).min(all.wide() as usize - left), (seen.high().max(0) as usize).min(all.high() as usize - top));
    let row = all.wide() as usize;
    let px: Vec<u32> = p.pixels().chunks(row).skip(top).take(h).flat_map(|r| r[left..left + w].iter().map(|c| c | 0xff00_0000)).collect();
    // Some draw in ways that leave nothing here.
    px.iter().any(|c| c & 0xff_ffff != 0).then_some((w, h, px))
}

/// Capture the full virtual screen as ARGB pixels.
pub fn capture_screen() -> Outcome<Option<Capture>> {
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const SRCCOPY: u32 = 0x00CC_0020;
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if w <= 0 || h <= 0 {
        return Err("no screen found".into());
    }
    let Some(mut p) = Picture::new((w, h)) else {
        return Err("could not allocate capture buffer".into());
    };
    let screen_dc = unsafe { GetDC(0) };
    if screen_dc == 0 {
        return Err("could not read the screen".into());
    }
    let ok = unsafe { BitBlt(p.dc, 0, 0, w, h, screen_dc, x, y, SRCCOPY) } != 0;
    unsafe {
        ReleaseDC(0, screen_dc);
        GdiFlush();
    }
    if !ok {
        return Err("screen capture failed".into());
    }
    let px: Vec<u32> = p.pixels().iter().map(|c| c | 0xff00_0000).collect();
    Ok(Some(Capture::Pixels(w as usize, h as usize, px)))
}
