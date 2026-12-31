//! What the launcher needs from a desktop, and nothing about any one of them.
//! Each platform crate implements [`Host`]; the interface only knows this.

pub mod keys;
pub mod system;

use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    Menu,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// `letter` is the Latin letter on the key, whatever layout is active, so
    /// shortcuts work in every language.
    Key { key: Key, letter: char, mods: Mods },
    Mods(Mods),
    Move(f32, f32),
    Leave,
    Press(Button),
    Release(Button),
    /// Distance in logical pixels; `smooth` comes from a touchpad.
    Scroll { dx: f32, dy: f32, smooth: bool },
    /// A click somewhere else, or another window took the keyboard.
    Dismissed,
    /// The surface can take a new picture: it appeared, or its scale changed.
    Ready,
    /// The compositor showed the last picture and is ready for the next.
    Frame,
    Copied(Clip),
    WindowsChanged,
    /// A window of our own got another size: this much shows, in logical
    /// pixels. `full` when it fills the screen or a side of it.
    Resized { w: u32, h: u32, full: bool, maximized: bool },
    /// The files of [`Host::drag`] were dropped, `true` if something took them.
    Dragged(bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor {
    Arrow,
    Hand,
    Text,
    Grab,
    Cross,
    /// Over an edge or a corner that can be pulled.
    Across,
    UpDown,
    /// The corners at the top left and the bottom right.
    Falling,
    /// The other two.
    Rising,
}

/// Something on the clipboard.
#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    Text(String),
    /// Encoded image bytes and their type.
    Image(Arc<Vec<u8>>, String),
    Files(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Window {
    pub id: String,
    pub title: String,
    /// The desktop file name, usually.
    pub app: String,
    pub active: bool,
    pub minimized: bool,
    pub desktop: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowAction {
    Activate,
    Close,
    Minimize,
}

/// The glass behind the interface, in logical pixels of the surface.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Shape {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
}

/// Where a surface goes on the screen: -1 is left or top, 0 the middle, 1
/// right or bottom, and a `y` of 2 is somewhat above the middle. `gap` keeps
/// the glass away from the edge.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Place {
    pub x: i8,
    pub y: i8,
    pub gap: f32,
}

/// Pixels to paint, premultiplied ARGB.
pub struct Frame<'a> {
    pub px: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    /// Whether they still hold what was last painted.
    pub kept: bool,
}

/// A picture that goes along with the pointer, its corner at the tip:
/// premultiplied ARGB, as large as the frames are.
pub struct Sticker {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

/// A part of a picture in pixels: from the left, the top, and up to the right
/// and the bottom.
pub type Part = [i32; 4];

/// How a window of our own can change its size.
pub struct Sizing {
    /// The room around the glass for its shadow: left, top, right, bottom.
    /// It goes when the window fills the screen or a side of it.
    pub margin: [u32; 4],
    /// The smallest the glass gets.
    pub min: (u32, u32),
    /// How far outside its edges it can still be taken hold of.
    pub grab: u32,
}

pub trait Host {
    /// Put a surface of this logical size on the active screen. `glass` is the
    /// largest the glass in it gets, which is what stands at `place`. `token`
    /// is permission to take the focus, where the desktop asks for one.
    fn show(&mut self, w: u32, h: u32, glass: Shape, place: Place, token: Option<&str>);
    fn hide(&mut self);
    fn visible(&self) -> bool;
    /// Whether the desktop blurs what is behind the glass.
    fn blurs(&self) -> bool;
    /// The surface can be painted now. False while the last frame is pending.
    fn ready(&self) -> bool;
    /// Paint one frame. `glass` is where there is glass: clicks outside it
    /// belong to the desktop, and the blur follows it. `paint` tells which
    /// parts look different from the last frame.
    fn draw(&mut self, glass: &[Shape], paint: &mut dyn FnMut(Frame) -> Vec<Part>);
    fn cursor(&mut self, c: Cursor);
    fn copy(&mut self, c: &Clip);
    /// Let the files go with the pointer, whose left button is down, to be
    /// dropped in another program. The surface steps aside once the pointer
    /// leaves it. Says whether that began; [`Event::Dragged`] is its end.
    fn drag(&mut self, _files: &[String], _picture: Sticker) -> bool {
        false
    }
    fn windows(&self) -> Vec<Window>;
    fn window(&mut self, id: &str, action: WindowAction);
    /// Take the keyboard back if another window has it, though this one shows.
    /// Says whether that was so.
    fn regain(&mut self) -> bool {
        false
    }
    /// Permission for a program we start to take the focus.
    fn focus_token(&mut self) -> Option<String>;
    /// Wait up to `timeout` milliseconds, then hand over what happened.
    /// Returns early when [`Waker::wake`] is called.
    fn events(&mut self, timeout: Option<u32>, out: &mut Vec<Event>);
}
