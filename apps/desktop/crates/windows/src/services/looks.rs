//! The colours and the manners that were chosen for Windows itself.

use sys::windows::registry::{self, Root};

const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";

/// The accent colour, as 0xrrggbb.
pub fn accent() -> Option<u32> {
    let c = registry::number(Root::User, "Software\\Microsoft\\Windows\\DWM", "AccentColor")?;
    Some((c & 0xff) << 16 | c & 0xff00 | c >> 16 & 0xff)
}

/// The colours of windows, by whether applications are to be light.
pub fn window_colors() -> Option<(u32, u32)> {
    let light = registry::number(Root::User, THEME, "AppsUseLightTheme")? != 0;
    Some(if light { (0xffffff, 0xf3f3f3) } else { (0x2b2b2b, 0x202020) })
}

/// False for people who turned movement off.
pub fn animations() -> bool {
    #[link(name = "user32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn SystemParametersInfoW(what: u32, n: u32, out: *mut i32, flags: u32) -> i32;
    }
    let mut on = 1;
    unsafe { SystemParametersInfoW(0x1042, 0, &mut on, 0) };
    on != 0
}
