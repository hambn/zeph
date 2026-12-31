//! The Wayland client: one surface for the launcher, unseen ones that catch
//! clicks elsewhere, input, the clipboard and the list of windows.

mod as_host;
mod clipboard;
mod drag;
mod events;
mod focus;
mod handover;
mod input;
mod pixels;
mod surface;
mod toplevel;
pub use clipboard::{decode_url, encode_url};
pub use handover::HANDOVER;
pub use host::Sizing;

use crate::linux::keys::{Keymap, State};
use crate::linux::windows::Windows;
use crate::linux::wire::Wire;
use host::{Clip, Cursor, Event, Shape};
use sys::Map;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// What an object id stands for, so its events can be read.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Is {
    Registry,
    Sync,
    Seat,
    Pointer,
    Keyboard,
    Output,
    Surface,
    LayerSurface,
    XdgBase,
    XdgSurface,
    Toplevel,
    FrameCallback,
    Scale,
    Effects,
    Device,
    Offer,
    Source,
    /// The clipboard's device again, for dragging, where it isn't used to copy.
    Dragger,
    DragSource,
    Token,
    PlasmaWindows,
    PlasmaWindow,
    WlrWindows,
    WlrWindow,
    Catcher(usize),
    Dead,
}

#[derive(Default)]
pub struct Globals {
    pub registry: u32,
    pub compositor: u32,
    pub shm: u32,
    pub layers: u32,
    pub xdg: u32,
    pub blur: u32,
    pub old_blur: u32,
    pub fractional: u32,
    pub viewporter: u32,
    pub pixel: u32,
    pub cursors: u32,
    pub activation: u32,
    pub data_control: u32,
    pub inhibit: u32,
    pub data_control_ext: bool,
    pub data_manager: u32,
    pub data_manager_version: u32,
    pub seat: u32,
}

struct Buffer {
    id: u32,
    map: Map,
    /// Whether something was painted on it.
    painted: bool,
}

struct Panel {
    surface: u32,
    role: u32,
    top: u32,
    /// What the role was asked of, and what asks whether we are still there.
    base: u32,
    viewport: u32,
    fractional: u32,
    effect: u32,
    size: (u32, u32),
    scale: f32,
    pixels: (usize, usize),
    buffer: Option<Buffer>,
    /// Nothing of this buffer is on the screen yet.
    fresh: bool,
    configured: bool,
    waiting: bool,
    focused: bool,
    glass: Vec<Shape>,
    /// The room around what shows.
    margin: [u32; 4],
    /// The size of what shows when it does not fill anything.
    floating: (u32, u32),
    /// What the desktop asks for: width, height, full, maximized.
    asked: Option<(u32, u32, bool, bool)>,
    /// The same, until the rest of what belongs to it is there.
    coming: Option<(u32, u32, bool, bool)>,
    /// The last of these that was taken on.
    state: (bool, bool),
}

#[derive(Default)]
struct Output {
    name: u32,
    id: u32,
    width: f32,
    height: f32,
    scale: f32,
}

struct Catcher {
    surface: u32,
    role: u32,
    viewport: u32,
    buffer: u32,
}

/// Lets other threads interrupt the wait for events.
#[derive(Clone)]
pub struct Waker(Arc<UnixStream>);
impl Waker {
    pub fn wake(&self) {
        use std::io::Write;
        let _ = (&*self.0).write(&[1]);
    }
}

pub struct Client {
    pub w: Wire,
    pub is: HashMap<u32, Is>,
    pub g: Globals,
    outputs: Vec<Output>,
    /// The output the panel was last on.
    last_output: u32,
    pointer: u32,
    keyboard: u32,
    cursor_device: u32,
    cursor: Cursor,
    enter_serial: u32,
    pub serial: u32,
    /// The one of the last button pressed.
    press_serial: u32,
    map: Keymap,
    state: State,
    dead: Option<char>,
    repeat: (u32, u32),
    held: Option<(u32, Instant)>,
    panel: Option<Panel>,
    /// The pictures of the version before, one of them on screen until ours is.
    former: Vec<u32>,
    catchers: Vec<Catcher>,
    /// Keeps the desktop from taking shortcuts, while one is chosen.
    inhibitor: u32,
    over: u32,
    scroll: (f32, f32, bool),
    pub out: Vec<Event>,
    pub windows: Windows,
    pub device: u32,
    plain_device: u32,
    dragger: u32,
    drag: Option<drag::Drag>,
    /// What was offered to the dragger, to be thrown away.
    unwanted: Vec<u32>,
    offers: HashMap<u32, Vec<String>>,
    sources: HashMap<u32, Arc<Clip>>,
    clips: (Sender<Option<Clip>>, Receiver<Option<Clip>>),
    wake: (UnixStream, Waker),
    token: Option<String>,
    synced: bool,
    layered: bool,
    /// A title and an id, to be a window like any other instead of a panel
    /// that floats above everything.
    pub window: Option<(&'static str, &'static str)>,
    /// Lets such a window be resized and maximized.
    pub sizing: Option<Sizing>,
    /// KWin moves the blur of a window by where its geometry begins.
    shifts_blur: bool,
    /// Leave copied pictures where they are: nobody wants them.
    pub no_pictures: bool,
    /// Whether to leave what is behind the glass as it is.
    pub no_blur: bool,
    /// Extra sockets to wait on: the owner reads them itself.
    pub also: Vec<i32>,
    pub lost: bool,
}

impl Client {
    pub fn connect() -> std::io::Result<Client> {
        let mut c = Client::over(Wire::connect()?)?;
        c.greet()?;
        Ok(c)
    }

    fn over(w: Wire) -> std::io::Result<Client> {
        let (a, b) = UnixStream::pair()?;
        a.set_nonblocking(true)?;
        b.set_nonblocking(true)?;
        Ok(Client {
            w,
            is: HashMap::new(),
            g: Globals::default(),
            outputs: Vec::new(),
            last_output: 0,
            pointer: 0,
            keyboard: 0,
            cursor_device: 0,
            cursor: Cursor::Arrow,
            enter_serial: 0,
            serial: 0,
            press_serial: 0,
            map: Keymap::default(),
            state: State::default(),
            dead: None,
            repeat: (30, 400),
            held: None,
            panel: None,
            former: Vec::new(),
            catchers: Vec::new(),
            inhibitor: 0,
            over: 0,
            scroll: (0.0, 0.0, false),
            out: Vec::new(),
            windows: Windows::default(),
            device: 0,
            plain_device: 0,
            dragger: 0,
            drag: None,
            unwanted: Vec::new(),
            no_pictures: false,
            no_blur: false,
            offers: HashMap::new(),
            sources: HashMap::new(),
            clips: std::sync::mpsc::channel(),
            wake: (a, Waker(Arc::new(b))),
            token: None,
            synced: false,
            layered: false,
            window: None,
            sizing: None,
            shifts_blur: std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == "KDE")),
            also: Vec::new(),
            lost: false,
        })
    }

    /// Learn what the desktop offers, and take of it what is needed here.
    fn greet(&mut self) -> std::io::Result<()> {
        let c = self;
        let r = c.new(Is::Registry);
        c.g.registry = r;
        c.w.req(1, 1).u(r);
        c.round_trip();
        c.layered = c.g.layers != 0 && std::env::var_os("ZEPH_NO_LAYER").is_none();
        if c.g.compositor == 0 || c.g.shm == 0 || (!c.layered && c.g.xdg == 0) {
            return Err(std::io::Error::other("this desktop lacks the Wayland interfaces the window needs"));
        }
        if c.g.data_control != 0 && c.g.seat != 0 {
            let (m, s) = (c.g.data_control, c.g.seat);
            c.device = c.new(Is::Device);
            let d = c.device;
            c.w.req(m, 1).u(d).u(s);
        } else if c.g.data_manager != 0 && c.g.seat != 0 {
            // Without data control the clipboard shows itself only while the
            // panel has the focus, so its history grows each time it opens.
            let (m, s) = (c.g.data_manager, c.g.seat);
            c.plain_device = c.new(Is::Device);
            let d = c.plain_device;
            c.w.req(m, 1).u(d).u(s);
        }
        c.round_trip();
        Ok(())
    }

    pub fn waker(&self) -> Waker {
        self.wake.1.clone()
    }

    pub fn new(&mut self, is: Is) -> u32 {
        let id = self.w.id();
        self.is.insert(id, is);
        id
    }

    /// The object is gone on our side; its id is reused once the compositor agrees.
    pub fn dead(&mut self, id: u32) {
        if id >= 0xff00_0000 {
            // The compositor made this one, and never says it is done with it.
            self.is.remove(&id);
        } else if id != 0 {
            self.is.insert(id, Is::Dead);
        }
    }

    fn destroy(&mut self, id: u32, op: u16) {
        if id != 0 {
            self.w.req(id, op);
            self.dead(id);
        }
    }

    /// Wait until the compositor has answered everything sent so far.
    pub fn round_trip(&mut self) {
        self.synced = false;
        let id = self.new(Is::Sync);
        self.w.req(1, 0).u(id);
        let start = Instant::now();
        while !self.synced && !self.lost && start.elapsed() < Duration::from_secs(5) {
            self.pump(Some(1000));
        }
    }

    fn pump(&mut self, timeout: Option<u32>) {
        if self.w.flush().is_err() {
            self.lost = true;
            return;
        }
        let mut fds = vec![(self.w.fd(), false), (self.wake.0.as_raw_fd(), false)];
        fds.extend(self.also.iter().map(|f| (*f, false)));
        let ready = sys::wait(&fds, timeout);
        if ready[1] {
            use std::io::Read;
            let _ = (&self.wake.0).read(&mut [0; 64]);
        }
        if ready[0] && self.w.fill().is_err() {
            self.lost = true;
        }
        while let Some((id, op, a)) = self.w.next() {
            self.event(id, op, a);
        }
        // Only the latest of the sizes asked for is worth taking on.
        self.resize();
        while let Ok(c) = self.clips.1.try_recv() {
            if let Some(c) = c {
                self.out.push(Event::Copied(c));
            }
        }
    }
}
