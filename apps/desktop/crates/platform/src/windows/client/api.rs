//! The parts of Windows that the windows here are made with.

use std::ffi::{c_char, c_void};
use sys::windows::Handle;

pub type Procedure = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
pub struct Class {
    pub size: u32,
    pub style: u32,
    pub procedure: Procedure,
    pub extra: [i32; 2],
    pub program: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub back: Handle,
    pub menu: *const u16,
    pub name: *const u16,
    pub small_icon: Handle,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn wide(&self) -> i32 {
        self.right - self.left
    }
    pub fn high(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
#[derive(Default)]
pub struct Message {
    pub window: Handle,
    pub what: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub at: Point,
    pub private: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct Monitor {
    pub size: u32,
    pub all: Rect,
    /// Without the taskbar.
    pub work: Rect,
    pub flags: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct Tracking {
    pub size: u32,
    pub flags: u32,
    pub window: Handle,
    pub hover: u32,
}

#[repr(C)]
#[derive(Default)]
pub struct Limits {
    pub reserved: Point,
    pub full_size: Point,
    pub full_at: Point,
    pub least: Point,
    pub most: Point,
}

#[repr(C)]
#[derive(Default)]
pub struct BitmapInfo {
    pub size: u32,
    pub w: i32,
    pub h: i32,
    pub planes: u16,
    pub bits: u16,
    pub rest: [u32; 7],
}

/// What one program hands another in a message.
#[repr(C)]
pub struct Parcel {
    pub kind: usize,
    pub len: u32,
    pub data: *const c_void,
}

/// How a picture is put on a window with clear parts.
#[repr(C)]
pub struct Layer {
    pub size: u32,
    pub screen: Handle,
    pub to: *const Point,
    pub large: *const Point,
    pub from: Handle,
    pub at: *const Point,
    pub key: u32,
    pub blend: *const u32,
    pub flags: u32,
    /// The part that is new, or all of it.
    pub part: *const Rect,
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn RegisterClassExW(c: *const Class) -> u16;
    pub fn CreateWindowExW(extra: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, program: Handle, data: *mut c_void) -> Handle;
    pub fn DestroyWindow(h: Handle) -> i32;
    pub fn DefWindowProcW(h: Handle, what: u32, w: usize, l: isize) -> isize;
    pub fn ShowWindow(h: Handle, how: i32) -> i32;
    pub fn SetWindowPos(h: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub fn GetMessageW(m: *mut Message, h: Handle, from: u32, to: u32) -> i32;
    pub fn TranslateMessage(m: *const Message) -> i32;
    pub fn DispatchMessageW(m: *const Message) -> isize;
    pub fn PostMessageW(h: Handle, what: u32, w: usize, l: isize) -> i32;
    pub fn SendMessageW(h: Handle, what: u32, w: usize, l: isize) -> isize;
    pub fn SendMessageTimeoutW(h: Handle, what: u32, w: usize, l: isize, flags: u32, wait: u32, out: *mut usize) -> isize;
    pub fn UpdateLayeredWindowIndirect(h: Handle, how: *const Layer) -> i32;
    pub fn SetTimer(h: Handle, id: usize, after: u32, f: usize) -> usize;
    pub fn KillTimer(h: Handle, id: usize) -> i32;
    pub fn AttachThreadInput(one: u32, other: u32, on: i32) -> i32;
    pub fn IsHungAppWindow(h: Handle) -> i32;
    pub fn GetDC(h: Handle) -> Handle;
    pub fn ReleaseDC(h: Handle, dc: Handle) -> i32;
    pub fn ValidateRect(h: Handle, r: *const Rect) -> i32;
    pub fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub fn GetDpiForWindow(h: Handle) -> u32;
    pub fn GetSystemMetricsForDpi(what: i32, dpi: u32) -> i32;
    pub fn GetSystemMetrics(what: i32) -> i32;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn MonitorFromPoint(p: Point, how: u32) -> Handle;
    pub fn GetMonitorInfoW(m: Handle, out: *mut Monitor) -> i32;
    pub fn SetForegroundWindow(h: Handle) -> i32;
    pub fn GetForegroundWindow() -> Handle;
    pub fn AllowSetForegroundWindow(pid: u32) -> i32;
    pub fn SetFocus(h: Handle) -> Handle;
    pub fn SetCapture(h: Handle) -> Handle;
    pub fn ReleaseCapture() -> i32;
    pub fn TrackMouseEvent(t: *mut Tracking) -> i32;
    pub fn ScreenToClient(h: Handle, p: *mut Point) -> i32;
    pub fn ClientToScreen(h: Handle, p: *mut Point) -> i32;
    pub fn LoadCursorW(program: Handle, name: usize) -> Handle;
    pub fn SetCursor(c: Handle) -> Handle;
    pub fn LoadImageW(program: Handle, name: usize, kind: u32, w: i32, h: i32, flags: u32) -> Handle;
    pub fn GetKeyState(key: i32) -> i16;
    pub fn GetAsyncKeyState(key: i32) -> i16;
    pub fn GetKeyboardState(keys: *mut u8) -> i32;
    pub fn GetKeyboardLayout(thread: u32) -> Handle;
    pub fn ToUnicodeEx(key: u32, scan: u32, keys: *const u8, out: *mut u16, len: i32, flags: u32, layout: Handle) -> i32;
    pub fn MapVirtualKeyExW(code: u32, how: u32, layout: Handle) -> u32;
    pub fn SetWindowTextW(h: Handle, text: *const u16) -> i32;
    pub fn GetWindowTextW(h: Handle, out: *mut u16, len: i32) -> i32;
    pub fn GetWindowTextLengthW(h: Handle) -> i32;
    pub fn IsZoomed(h: Handle) -> i32;
    pub fn IsIconic(h: Handle) -> i32;
    pub fn IsWindowVisible(h: Handle) -> i32;
    pub fn SetWindowLongPtrW(h: Handle, what: i32, value: isize) -> isize;
    pub fn GetSystemMenu(h: Handle, back: i32) -> Handle;
    pub fn TrackPopupMenu(menu: Handle, flags: u32, x: i32, y: i32, zero: i32, h: Handle, r: *const Rect) -> i32;
    pub fn EnableMenuItem(menu: Handle, item: u32, how: u32) -> i32;
    pub fn FindWindowExW(parent: Handle, after: Handle, class: *const u16, title: *const u16) -> Handle;
    pub fn GetWindowThreadProcessId(h: Handle, pid: *mut u32) -> u32;
    pub fn EnumWindows(f: unsafe extern "system" fn(Handle, isize) -> i32, l: isize) -> i32;
    pub fn GetWindow(h: Handle, which: u32) -> Handle;
    pub fn GetWindowLongW(h: Handle, which: i32) -> i32;
    pub fn RegisterShellHookWindow(h: Handle) -> i32;
    pub fn DeregisterShellHookWindow(h: Handle) -> i32;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn SendInput(n: u32, inputs: *const Input, size: i32) -> u32;
}

/// One pressed or released key, or a movement of the mouse.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Input {
    pub kind: u32,
    pub pad: u32,
    pub key: u16,
    pub scan: u16,
    pub flags: u32,
    pub time: u32,
    pub pad2: u32,
    pub extra: usize,
    pub rest: u64,
}

#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub fn DeleteDC(dc: Handle) -> i32;
    pub fn CreateDIBSection(dc: Handle, info: *const BitmapInfo, usage: u32, bits: *mut *mut u32, section: Handle, offset: u32) -> Handle;
    pub fn SelectObject(dc: Handle, o: Handle) -> Handle;
    pub fn DeleteObject(o: Handle) -> i32;
    pub fn BitBlt(to: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, fx: i32, fy: i32, how: u32) -> i32;
    pub fn GdiFlush() -> i32;
}

#[repr(C)]
#[derive(Default)]
pub struct Margins(pub [i32; 4]);

#[link(name = "dwmapi", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn DwmSetWindowAttribute(h: Handle, which: u32, value: *const u32, size: u32) -> i32;
    pub fn DwmGetWindowAttribute(h: Handle, which: u32, value: *mut c_void, size: u32) -> i32;
    pub fn DwmExtendFrameIntoClientArea(h: Handle, m: *const Margins) -> i32;
    pub fn DwmGetCompositionTimingInfo(h: Handle, out: *mut c_void) -> i32;
}

#[link(name = "shcore", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn GetDpiForMonitor(m: Handle, how: u32, x: *mut u32, y: *mut u32) -> i32;
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    pub fn GetCurrentThreadId() -> u32;
    pub fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> Handle;
    pub fn SetEvent(h: Handle) -> i32;
    pub fn ResetEvent(h: Handle) -> i32;
    pub fn LoadLibraryExW(name: *const u16, file: Handle, how: u32) -> Handle;
    pub fn GetProcAddress(from: Handle, name: *const c_char) -> *const c_void;
    fn GetCurrentThread() -> Handle;
    fn GetCurrentProcess() -> Handle;
    fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
    fn SetProcessInformation(process: Handle, what: u32, value: *const c_void, size: u32) -> i32;
    pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    pub fn CreateWaitableTimerExW(security: *const c_void, name: *const u16, flags: u32, access: u32) -> Handle;
    pub fn SetWaitableTimer(h: Handle, due: *const i64, period: i32, done: usize, arg: usize, resume: i32) -> i32;
    pub fn WaitForMultipleObjects(n: u32, handles: *const Handle, all: i32, wait: u32) -> u32;
    pub fn QueryPerformanceCounter(out: *mut i64) -> i32;
    pub fn QueryPerformanceFrequency(out: *mut i64) -> i32;
}

/// This program, as the place its own icon and window classes belong to.
pub fn program() -> Handle {
    unsafe { GetModuleHandleW(std::ptr::null()) }
}

/// Have the calling thread run before all others: it does little, and someone
/// waits for it.
pub fn urgent() {
    unsafe { SetThreadPriority(GetCurrentThread(), 15) };
}

/// Have the calling thread run a little before those of others.
pub fn soon() {
    unsafe { SetThreadPriority(GetCurrentThread(), 1) };
}

/// Windows slows down programs without a window in front, and rounds the times
/// they wait for. This one is to be there at once when it is called.
pub fn stay_awake() {
    // The version, then what this decides: the speed and the times. Neither is
    // to be held back.
    let how = [1u32, 1 | 4, 0];
    unsafe { SetProcessInformation(GetCurrentProcess(), 4, how.as_ptr().cast(), 12) };
}
