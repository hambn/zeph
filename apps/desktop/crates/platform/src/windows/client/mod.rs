//! The windows of Zeph on Windows: the panel of the launcher or the window of
//! the app, their input, the clipboard, and the windows of others.

pub(crate) mod api;
mod clipboard;
mod desk;
mod drag;
pub mod door;
mod frame;
mod glass;
mod input;
pub mod keys;
mod panel;
mod pixels;
pub(crate) mod windows;
pub use host::Sizing;
pub(crate) use windows::act_on;

use api::*;
use desk::{ask, desk, news};
use host::{Clip, Cursor, Event, Frame, Host, Part, Place, Shape, Sticker, Window, WindowAction};
pub(crate) use pixels::Picture;
use pixels::Rhythm;
use sys::windows::{Handle, wide};

/// Lets other threads interrupt the wait for events.
#[derive(Clone)]
pub struct Waker;
impl Waker {
    pub fn wake(&self) {
        desk::wake();
    }
}

pub struct Client {
    /// A title and an id, to be a window like any other instead of a panel
    /// that floats above everything.
    pub window: Option<(&'static str, &'static str)>,
    /// Lets such a window be resized and maximized.
    pub sizing: Option<Sizing>,
    /// Leave copied pictures where they are: nobody wants them.
    pub no_pictures: bool,
    /// Whether to leave what is behind the glass as it is.
    pub no_blur: bool,
    /// Whether what it shows is dark, for what Windows draws around it.
    pub dark: bool,
    /// Windows never goes away under a program.
    pub lost: bool,
    picture: Option<Picture>,
    rhythm: Rhythm,
    /// The last picture is not on the screen yet.
    waiting: bool,
    follows: bool,
    /// Whether the window has glass and is dark, as Windows was last told.
    dressed: Option<(bool, bool)>,
}

impl Client {
    pub fn connect() -> Result<Client, String> {
        desk::start()?;
        stay_awake();
        soon();
        Ok(Client { window: None, sizing: None, no_pictures: false, no_blur: false, dark: true, lost: false, picture: None, rhythm: Rhythm::new(), waiting: false, follows: false, dressed: None })
    }

    pub fn waker(&self) -> Waker {
        Waker
    }

    /// Copies belong to Windows; they stay when this program ends.
    pub fn holds_copy(&self) -> bool {
        false
    }

    fn handle(&self) -> Option<Handle> {
        desk().face.as_ref().map(|f| f.h)
    }

    fn own(&self, f: impl FnOnce(Handle)) {
        if let Some(h) = self.handle() {
            ask(|| f(h));
        }
    }

    /// Let the pointer that is pressed carry the window along.
    pub fn carry(&mut self) {
        self.own(|h| frame::pull(h, 2));
    }

    /// Let it pull an edge or a corner: 1 is the top, 2 the bottom, 4 the
    /// left, 8 the right, and a corner is two of them.
    pub fn stretch(&mut self, edges: u32) {
        let part = match edges {
            1 => 12,
            2 => 15,
            4 => 10,
            5 => 13,
            6 => 16,
            9 => 14,
            10 => 17,
            _ => 11,
        };
        self.own(|h| frame::pull(h, part));
    }

    /// Have every key come here, also those that are shortcuts of Windows.
    pub fn all_keys(&mut self, on: bool) {
        keys::record(self.handle().filter(|_| on));
    }

    /// The menu Windows has for a window, at a place in it.
    pub fn window_menu(&mut self, x: i32, y: i32) {
        let scale = desk().face.as_ref().map_or(1.0, |f| f.scale);
        // It stays up until something is chosen, so nobody waits for it.
        self.own(|h| unsafe { _ = PostMessageW(h, frame::MENU, 0, pack(x, y, scale)) });
    }

    pub fn set_title(&mut self, title: &str) {
        self.own(|h| frame::title(h, title));
    }

    /// The room for windows on the screen that is used, in their own sizes.
    pub fn screen(&self) -> Option<(u32, u32)> {
        let (r, scale) = ask(panel::screen);
        Some(((r.wide() as f32 / scale) as u32, (r.high() as f32 / scale) as u32))
    }

    pub fn minimize(&mut self) {
        self.own(|h| unsafe { _ = PostMessageW(h, 0x112, 0xf020, 0) });
    }

    pub fn maximize(&mut self, on: bool) {
        self.own(|h| unsafe { _ = PostMessageW(h, 0x112, if on { 0xf030 } else { 0xf120 }, 0) });
    }

    /// Come to the front.
    pub fn raise(&mut self, _token: &str) {
        self.own(|h| unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, 9);
            }
            panel::to_front(h);
        });
    }

    /// Where the button is that fills the screen.
    pub fn maximize_at(&mut self, s: Shape) {
        if let Some(f) = &mut desk().face {
            f.maximize = s;
        }
    }
}

fn pack(x: i32, y: i32, scale: f32) -> isize {
    let px = |v: i32| (v as f32 * scale) as i32 as u16 as isize;
    px(x) | px(y) << 16
}

impl Host for Client {
    fn show(&mut self, w: u32, h: u32, glass: Shape, place: Place, _token: Option<&str>) {
        if self.visible() {
            return;
        }
        // Whatever ended the last time does not end this one.
        desk().out.retain(|e| !matches!(e, Event::Dismissed));
        let (title, sizing, blur) = (self.window.map(|w| w.0), self.sizing.as_ref().map_or((0, 0), |s| s.min), !self.no_blur);
        let up = ask(|| match title {
            Some(t) => frame::open(t, (w, h), sizing, blur),
            None => {
                windows::follow(true);
                panel::open((w, h), glass, place)
            }
        });
        self.waiting = false;
        self.dressed = None;
        if up {
            desk::tell(Event::Ready);
        }
    }

    fn hide(&mut self) {
        let window = self.window.is_some();
        ask(|| {
            if window {
                frame::close();
            } else {
                windows::follow(false);
                panel::close();
            }
        });
        self.picture = None;
        self.rhythm.rest();
    }

    fn visible(&self) -> bool {
        desk().face.is_some()
    }

    fn blurs(&self) -> bool {
        glass::works()
    }

    fn ready(&self) -> bool {
        !self.waiting && !drag::aside() && self.handle().is_some_and(|h| unsafe { IsIconic(h) == 0 })
    }

    fn draw(&mut self, shapes: &[Shape], paint: &mut dyn FnMut(Frame) -> Vec<Part>) {
        let Some((size, scale, moved, fresh)) = desk().face.as_mut().map(|f| {
            let moved = f.shapes != shapes;
            if moved {
                f.shapes = shapes.to_vec();
            }
            (f.size, f.scale, moved, std::mem::take(&mut f.fresh))
        }) else {
            return;
        };
        let kept = self.picture.as_ref().is_some_and(|p| p.size == size);
        if !kept {
            // The old one first, so that there are never two.
            self.picture = None;
            self.picture = Picture::new(size);
        }
        let Some(p) = &mut self.picture else { return };
        let all: Part = [0, 0, size.0, size.1];
        let mut parts = paint(Frame { px: p.pixels(), w: size.0 as usize, h: size.1 as usize, scale, kept });
        let dc = p.dc;
        let look = (!self.no_blur, self.dark);
        let changed = self.dressed != Some(look);
        self.dressed = Some(look);
        if !kept || fresh || changed {
            parts = vec![all];
        }
        if self.window.is_some() {
            if changed {
                self.own(|h| {
                    frame::dress(h, look.0);
                    frame::darken(h, look.1);
                });
            }
            frame::present(dc, &parts);
        } else {
            panel::present(dc, &parts);
            if moved || changed {
                ask(|| panel::glaze(shapes, look.0));
            }
        }
        self.waiting = true;
        self.rhythm.next();
    }

    fn cursor(&mut self, c: Cursor) {
        let mut d = desk();
        if std::mem::replace(&mut d.cursor, c) != c && d.face.as_ref().is_some_and(input::over) {
            drop(d);
            ask(|| input::set_cursor(c));
        }
    }

    fn copy(&mut self, c: &Clip) {
        clipboard::copy(c);
    }

    fn drag(&mut self, files: &[String], picture: Sticker) -> bool {
        self.handle().is_some_and(|h| drag::start(h, files, picture))
    }

    fn windows(&self) -> Vec<Window> {
        windows::list()
    }

    fn window(&mut self, id: &str, action: WindowAction) {
        windows::act(id, action);
    }

    fn regain(&mut self) -> bool {
        let lost = self.handle().filter(|h| !matches!(unsafe { GetForegroundWindow() }, 0) && unsafe { GetForegroundWindow() } != *h);
        lost.inspect(|h| ask(|| panel::to_front(*h))).is_some()
    }

    /// A program started from the one in front may come to the front itself.
    fn focus_token(&mut self) -> Option<String> {
        None
    }

    fn events(&mut self, timeout: Option<u32>, out: &mut Vec<Event>) {
        desk().no_pictures = self.no_pictures;
        if !std::mem::replace(&mut self.follows, true) && self.window.is_none() {
            clipboard::follow();
        }
        // What is there already is not waited for, but neither is a picture
        // held back by a pointer that moves all the time.
        let wait = if desk().out.is_empty() { timeout.unwrap_or(u32::MAX) } else { 0 };
        if self.waiting {
            let on = [self.rhythm.tick, news()];
            if unsafe { WaitForMultipleObjects(2, on.as_ptr(), 0, wait) } == 0 {
                self.waiting = false;
                out.push(Event::Frame);
            }
        } else if wait > 0 {
            self.rhythm.rest();
            unsafe { WaitForMultipleObjects(1, &news(), 0, wait) };
        }
        out.append(&mut desk().out);
    }
}

/// Which application this process is, for the taskbar.
pub fn call_it(id: &str) {
    #[link(name = "shell32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
    }
    unsafe { SetCurrentProcessExplicitAppUserModelID(wide(id).as_ptr()) };
}
