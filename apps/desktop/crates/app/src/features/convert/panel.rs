use crate::item::{Act, Details, Mode, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use engine::convert::Clocks;
use host::Clip;

/// A moment in two places.
pub fn details(a: &App, k: &Clocks, d: &mut Details) {
    let x = k.answer(a.features.convert.shift);
    d.about = x.asked.clone();
    d.facts = x.forms.clone();
    d.acts.push(action(Glyph::Copy, format!("Copy {}", x.copy), "Enter", Act::Copy(Clip::Text(x.copy.clone()))));
    d.acts.push(action(Glyph::Text, "Copy both times", "Ctrl+Enter", Act::Copy(Clip::Text(k.both(a.features.convert.shift)))));
    if a.features.convert.shift != 0 {
        d.acts.push(action(Glyph::Restart, if k.now { "Back to now" } else { "Back to what was asked" }, "", Act::Shift(0)));
    }
    if a.mode == Mode::Home {
        d.acts.push(action(Glyph::Globe, "More places", "", Act::Type(Mode::Convert, a.field.text.trim().into())));
    }
}

/// Rates that are not here yet.
pub fn ask(m: Mode, text: &str, d: &mut Details) {
    d.acts.push(action(Glyph::Restart, "Get the rates", "Enter", Act::Fetch(m, text.to_string())));
}
