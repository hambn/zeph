//! What a key or a click does.

use crate::desk;
use crate::item::Mode;
use crate::launcher::App;
use crate::work::{Done, Lane};

/// A colour from anywhere on the screen.
pub fn pick(a: &mut App) {
    a.want_hide = true;
    a.kit.work.run(Lane::Slow, || {
        // Give the window time to be gone from the picture.
        std::thread::sleep(std::time::Duration::from_millis(120));
        let r = desk::system().pick_color();
        Some(Box::new(move |a: &mut App| match r {
            Ok(Some(c)) => {
                a.keep_color(c);
                a.want_show = Some((Mode::Colors, engine::colors::Shade::rgb(c).to_hex(), None));
            }
            Ok(None) => {}
            Err(e) => a.want_show = Some((Mode::Colors, String::new(), Some(format!("Could not pick a colour: {e}")))),
        }) as Done)
    });
}

/// Set it beside whatever is chosen next.
pub fn compare(a: &mut App, c: u32) {
    a.features.colours.second = Some(c);
    a.keep_color(c);
    a.describe();
}

/// The two compared, the other way round.
pub fn swap(a: &mut App, c: u32) {
    if let Some(s) = a.features.colours.second.replace(c) {
        a.keep_color(c);
        a.show_text(Mode::Colors, &engine::colors::Shade::rgb(s).to_hex());
    }
}

/// Out of the colours kept.
pub fn forget(a: &mut App, c: u32) {
    a.features.colours.colors.retain(|x| *x != c);
    a.features.save();
    a.rebuild(true);
}
