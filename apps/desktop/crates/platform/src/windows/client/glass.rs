//! The blur behind the panel. Windows blurs what is behind a window through
//! its compositor, which also rounds the corners; no 3D device is needed.

use super::api::DwmSetWindowAttribute;
use host::Shape;
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;
use sys::call;
use sys::windows::registry::{self, Root};
use sys::windows::{Com, Guid, Handle};

const COMPOSITOR: Guid = Guid::new(0xb403ca50_7f8c_4e83_985f_cc45060036d8);
const COMPOSITOR_3: Guid = Guid::new(0xc9dd8ef0_6eb1_4e3c_a658_675d9c64d4ab);
const COMPOSITOR_7: Guid = Guid::new(0xd3483fad_9a12_53ba_bfc8_88b7ff7977c6);
const FOR_DESKTOP: Guid = Guid::new(0x29e691fa_4567_4dca_b319_d0f207eb6807);
const TARGET: Guid = Guid::new(0xa1bea8ba_d726_4663_8129_6b5e7927ffa6);
const VISUAL: Guid = Guid::new(0x117e202d_a859_4c89_873b_c2aa566788e3);
const CONTAINER: Guid = Guid::new(0x02f6bc74_ed20_4773_afe6_d49b4a93db32);
const SPRITE: Guid = Guid::new(0x08e05581_1ad1_4f97_9757_402d76e4233b);
const BRUSH: Guid = Guid::new(0xab0d7608_30c0_40e9_b568_b60a6bd1fb46);
const CLIP: Guid = Guid::new(0x1ccd2a52_cfc7_4ace_9983_146bb8eb6a3c);
const RECTANGLE: Guid = Guid::new(0xb3e7549e_00b4_5b53_8be8_353f6c433101);
const FACTORY: Guid = Guid::new(0x770aae78_f26f_4dba_a829_253c83d1b387);

#[repr(C)]
struct QueueOptions {
    size: u32,
    thread: u32,
    apartment: u32,
}

#[link(name = "coremessaging", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateDispatcherQueueController(o: QueueOptions, out: *mut *mut c_void) -> i32;
}

#[link(name = "dxgi", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateDXGIFactory1(iid: *const Guid, out: *mut *mut c_void) -> i32;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetSystemMetrics(what: i32) -> i32;
}

/// Pieces of glass in one window.
struct Glass {
    window: Handle,
    compositor: Com,
    /// What holds the pieces.
    all: Com,
    brush: Com,
    pieces: Vec<Piece>,
    _keep: [Com; 2],
}

struct Piece {
    visual: Com,
    clip: Com,
    shown: Shape,
}

thread_local! {
    // It is quicker to keep it for the next time, and it takes next to nothing.
    static GLASS: RefCell<Option<Glass>> = const { RefCell::new(None) };
    // The compositor hands its work to a queue of this thread, which can only
    // ever have one.
    static QUEUE: RefCell<Option<Com>> = const { RefCell::new(None) };
}

impl Glass {
    fn new(window: Handle) -> Option<Glass> {
        let on = 1u32;
        if unsafe { DwmSetWindowAttribute(window, 17, &on, 4) } < 0 {
            return None;
        }
        QUEUE.with_borrow_mut(|q| {
            let options = QueueOptions { size: size_of::<QueueOptions>() as u32, thread: 2, apartment: 0 };
            *q = q.take().or_else(|| Com::out(|p| unsafe { CreateDispatcherQueueController(options, p) }));
            q.is_some()
        })
        .then_some(())?;
        let any = Com::activate("Windows.UI.Composition.Compositor")?;
        let compositor = any.query(&COMPOSITOR)?;
        let (interop, third) = (any.query(&FOR_DESKTOP)?, any.query(&COMPOSITOR_3)?);
        let target = Com::out(|p| call!(interop, 3, window => Handle, 0 => i32, p => *mut *mut c_void))?;
        let root = Com::out(|p| call!(compositor, 9, p => *mut *mut c_void))?;
        let holds = root.query(&CONTAINER)?;
        let all = Com::out(|p| call!(holds, 6, p => *mut *mut c_void))?;
        let brush = Com::out(|p| call!(third, 6, p => *mut *mut c_void))?.query(&BRUSH)?;
        call!(target.query(&TARGET)?, 7, root.query(&VISUAL)?.raw() => *mut c_void);
        Some(Glass { window, compositor, all, brush, pieces: Vec::new(), _keep: [target, root] })
    }

    fn piece(&self) -> Option<Piece> {
        let sprite = Com::out(|p| call!(self.compositor, 22, p => *mut *mut c_void))?;
        call!(sprite.query(&SPRITE)?, 7, self.brush.raw() => *mut c_void);
        let visual = sprite.query(&VISUAL)?;
        let seventh = self.compositor.query(&COMPOSITOR_7)?;
        let clip = Com::out(|p| call!(seventh, 8, p => *mut *mut c_void))?;
        call!(visual, 15, clip.query(&CLIP)?.raw() => *mut c_void);
        call!(self.all, 9, visual.raw() => *mut c_void);
        Some(Piece { visual, clip: clip.query(&RECTANGLE)?, shown: Shape::default() })
    }

    fn place(&mut self, shapes: &[Shape], scale: f32) {
        while self.pieces.len() < shapes.len() {
            let Some(p) = self.piece() else { return };
            self.pieces.push(p);
        }
        for (i, p) in self.pieces.iter_mut().enumerate() {
            let s = shapes.get(i).copied().unwrap_or_default();
            // Half a pixel less than the picture, whose edge is soft.
            let of = |v: f32, by: f32| (v * scale + by).max(0.0);
            let s = Shape { x: of(s.x, 0.5), y: of(s.y, 0.5), w: of(s.w, -1.0), h: of(s.h, -1.0), radius: of(s.radius, -0.5) };
            if s == p.shown {
                continue;
            }
            p.shown = s;
            call!(p.visual, 19, (s.w > 0.0) as u8 => u8);
            call!(p.visual, 21, [s.x, s.y, 0.0] => [f32; 3]);
            call!(p.visual, 36, [s.w, s.h] => [f32; 2]);
            // Left, top, right, bottom and the four corners.
            for (place, v) in [(13, 0.0), (17, 0.0), (15, s.w), (7, s.h)] {
                call!(p.clip, place, v => f32);
            }
            for corner in [9, 11, 19, 21] {
                call!(p.clip, corner, [s.radius; 2] => [f32; 2]);
            }
        }
    }
}

/// Put glass into a window at these places, in logical pixels. Only for the
/// thread of the windows.
pub fn place(window: Handle, shapes: &[Shape], scale: f32) {
    GLASS.with_borrow_mut(|g| {
        if g.as_ref().is_none_or(|g| g.window != window) {
            *g = Glass::new(window);
        }
        if let Some(g) = g {
            g.place(shapes, scale);
        }
    });
}

/// Make it anew the next time.
pub fn forget() {
    GLASS.with_borrow_mut(Option::take);
}

/// Whether Windows blurs now. Where it doesn't, glass would be black.
pub fn works() -> bool {
    static DRAWS: OnceLock<bool> = OnceLock::new();
    #[repr(C)]
    struct Power {
        states: [u8; 4],
        seconds: [u32; 2],
    }
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetSystemPowerStatus(out: *mut Power) -> i32;
    }
    let mut power = Power { states: [0; 4], seconds: [0; 2] };
    unsafe { GetSystemPowerStatus(&mut power) };
    let wanted = registry::number(Root::User, "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "EnableTransparency") != Some(0);
    let forced = registry::number(Root::Machine, "SOFTWARE\\Microsoft\\Windows\\Dwm", "ForceEffectMode") == Some(2);
    // Saving the battery turns it off, and so does working from afar.
    wanted && power.states[3] == 0 && (forced || unsafe { GetSystemMetrics(0x1000) } == 0 && *DRAWS.get_or_init(has_graphics)) && rounds()
}

/// Whether there is a graphics processor, and not only Windows drawing itself.
fn has_graphics() -> bool {
    let Some(factory) = Com::out(|p| unsafe { CreateDXGIFactory1(&FACTORY, p) }) else { return false };
    let mut p = null_mut();
    // The one that Windows itself uses is the first.
    if call!(factory, 12, 0 => u32, &mut p => *mut *mut c_void) < 0 {
        return false;
    }
    let Some(first) = (unsafe { Com::own(p) }) else { return false };
    // The name, ids and sizes of memory come before the flags.
    let mut about = [0u32; 80];
    call!(first, 10, about.as_mut_ptr() => *mut u32) >= 0 && about[76] & 2 == 0
}

/// Windows 11 can round glass; before that the panel is simply solid.
fn rounds() -> bool {
    registry::string(Root::Machine, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentBuildNumber").and_then(|b| b.parse::<u32>().ok()).is_some_and(|b| b >= 22000)
}
