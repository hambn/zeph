//! The question before Zeph is removed from the list of applications in
//! Windows, and what became of it. One window of Windows' own, with a page
//! for each: the question, the work, the end.

use super::{MessageBoxW, door, setup};
use engine::dirs;
use std::ptr::null;
use std::sync::OnceLock;
use sys::windows::{Handle, wide};

/// What Windows calls a TASKDIALOGCONFIG.
#[repr(C, packed)]
struct Page {
    size: u32,
    over: Handle,
    module: Handle,
    flags: u32,
    buttons: u32,
    window_title: *const u16,
    icon: usize,
    title: *const u16,
    text: *const u16,
    own_buttons: u32,
    own_list: usize,
    chosen: i32,
    radios: u32,
    radio_list: usize,
    radio: i32,
    check: usize,
    details: [usize; 3],
    foot_icon: usize,
    foot: usize,
    call: unsafe extern "system" fn(Handle, u32, usize, isize, isize) -> i32,
    data: isize,
    width: u32,
}

const _: () = assert!(size_of::<Page>() == 160);

type Show = unsafe extern "system" fn(*const Page, *mut i32, *mut i32, *mut i32) -> i32;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> Option<unsafe extern "system" fn()>;
}

#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn SendMessageW(window: Handle, message: u32, w: usize, l: isize) -> isize;
    fn SetForegroundWindow(window: Handle) -> i32;
    fn LoadIconW(program: Handle, name: usize) -> Handle;
}

const QUESTION: &str = "Remove Zeph?";
const ABOUT: &str = "Your settings and extensions go to the Recycle Bin. The program, your clipboard history, the models it fetched and everything else it keeps are deleted.";
const YES: usize = 6;
const NO: i32 = 7;
const CLOSE: usize = 8;
const ESC: u32 = 0x8;
const BUSY: u32 = 0x400;
const TICKS: u32 = 0x800;

/// How it ended: a title and a text. Empty until then.
static END: OnceLock<(&str, String)> = OnceLock::new();
static ICON: OnceLock<Handle> = OnceLock::new();

/// Remove all of it, and say what is left.
pub fn uninstall() -> Option<String> {
    door::end_all();
    setup::take_away();
    setup::erase();
    [setup::home_of_program(), dirs::chosen()].into_iter().find(|p| p.exists()).map(|p| sys::windows::backslashes(&dirs::text(&p)))
}

/// Ask first. Without a yes, nothing changes.
pub fn ask() {
    let mut pressed = 0;
    // Only this needs that library, so no other process of Zeph loads it.
    let show = unsafe { GetProcAddress(LoadLibraryW(wide("comctl32.dll").as_ptr()), c"TaskDialogIndirect".as_ptr().cast()) };
    let shown = show.is_some_and(|f| {
        let f: Show = unsafe { std::mem::transmute(f) };
        page(QUESTION, ABOUT, 2 | 4, NO, ESC, |p| unsafe { f(p, &mut pressed, std::ptr::null_mut(), std::ptr::null_mut()) }) == 0
    });
    if !shown {
        // Yes and No, with No chosen.
        if unsafe { MessageBoxW(0, wide(ABOUT).as_ptr(), wide(QUESTION).as_ptr(), 0x4 | 0x20 | 0x100) } != YES as i32 {
            std::process::exit(1602);
        }
        uninstall();
    } else if END.get().is_none() {
        // What installers of Windows say when someone changed their mind.
        std::process::exit(1602);
    }
    setup::sweep();
}

fn page<R>(title: &str, text: &str, buttons: u32, chosen: i32, flags: u32, show: impl FnOnce(&Page) -> R) -> R {
    let (window_title, title, text) = (wide("Zeph"), wide(title), wide(text));
    show(&Page {
        size: size_of::<Page>() as u32,
        over: 0,
        module: unsafe { GetModuleHandleW(null()) },
        flags,
        buttons,
        window_title: window_title.as_ptr(),
        // The one of the program, by its number.
        icon: 1,
        title: title.as_ptr(),
        text: text.as_ptr(),
        own_buttons: 0,
        own_list: 0,
        chosen,
        radios: 0,
        radio_list: 0,
        radio: 0,
        check: 0,
        details: [0; 3],
        foot_icon: 0,
        foot: 0,
        call: heard,
        data: flags as isize,
        width: 0,
    })
}

/// Windows tells here what happens in the window, and the flags of the page it
/// is on. 1 keeps it open.
unsafe extern "system" fn heard(window: Handle, what: u32, which: usize, _: isize, flags: isize) -> i32 {
    let busy = flags as u32 & BUSY != 0;
    // Windows copies what is on a page before this returns.
    let turn = |p: &Page| unsafe { SendMessageW(window, 0x465, 0, p as *const Page as isize) };
    // Turning a page takes the icon out of the title bar. It is loaded when
    // the window is made: later the program is no longer where it was.
    if what < 2 {
        let icon = *ICON.get_or_init(|| unsafe { LoadIconW(GetModuleHandleW(null()), 1) });
        unsafe { SendMessageW(window, 0x80, 0, icon) };
    }
    match (what, which) {
        // It was made.
        (0, _) => {
            unsafe { SetForegroundWindow(window) };
        }
        (2, YES) => {
            std::thread::spawn(|| {
                let _ = END.set(match uninstall() {
                    None => ("Zeph is removed", String::new()),
                    Some(left) => ("Zeph is not removed completely", format!("This is still there: {left}")),
                });
            });
            page("Removing Zeph…", "", 0x20, 0, BUSY | TICKS, turn);
            return 1;
        }
        // The page with the bar is there: set it going, and nobody can close it.
        (1, _) if busy => unsafe {
            SendMessageW(window, 0x46b, 1, 0);
            SendMessageW(window, 0x46f, CLOSE, 0);
        },
        // Several times a second.
        (4, _) if busy => {
            if let Some((title, text)) = END.get() {
                page(title, text, 0x20, 0, ESC, turn);
            }
        }
        (2, _) if busy => return 1,
        _ => (),
    }
    0
}
