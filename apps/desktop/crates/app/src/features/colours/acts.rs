//! What a key or a click does.

use crate::desk;
use crate::item::Mode;
use crate::launcher::App;
use crate::work::{Done, Lane};

/// What only colours do.
#[derive(Clone, Debug)]
pub enum ColorAct {
    /// Choose one from the screen.
    Pick,
    Compare(u32),
    /// Look at the compared colour, and compare it with this one.
    Swap(u32),
    Forget(u32),
}

pub fn run(a: &mut App, act: ColorAct) {
    match act {
        ColorAct::Pick => pick(a),
        ColorAct::Compare(c) => compare(a, c),
        ColorAct::Swap(c) => swap(a, c),
        ColorAct::Forget(c) => forget(a, c),
    }
}

/// A colour from anywhere on the screen.
fn pick(a: &mut App) {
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
fn compare(a: &mut App, c: u32) {
    a.features.colours.second = Some(c);
    a.keep_color(c);
    a.describe();
}

/// The two compared, the other way round.
fn swap(a: &mut App, c: u32) {
    if let Some(s) = a.features.colours.second.replace(c) {
        a.keep_color(c);
        a.show_text(Mode::Colors, &engine::colors::Shade::rgb(s).to_hex());
    }
}

/// Out of the colours kept.
fn forget(a: &mut App, c: u32) {
    a.features.colours.colors.retain(|x| *x != c);
    a.features.save();
    a.rebuild(true);
}
