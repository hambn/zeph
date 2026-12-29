use crate::item::{Act, Art, Details, Row, action};
use crate::ui::glyphs::Glyph;

/// An open window.
pub fn details(w: &host::Window, r: &Row, d: &mut Details) {
    use host::WindowAction as W;
    d.art = Art::Window(w.id.clone(), r.icon.clone());
    d.about = r.note.clone();
    for (on, g, t) in [(w.active, Glyph::Check, "Active"), (w.minimized, Glyph::Minimize, "Minimised"), (!w.desktop.is_empty(), Glyph::Grid, w.desktop.as_str())] {
        if on {
            d.tags.push((g, t.into(), None));
        }
    }
    d.acts.push(action(Glyph::Window, "Switch to it", "Enter", Act::Window(w.id.clone(), W::Activate)));
    d.acts.push(action(Glyph::Minimize, "Minimise", "Ctrl+Enter", Act::Window(w.id.clone(), W::Minimize)));
    d.acts.push(action(Glyph::Close, "Close", "Ctrl+Delete", Act::Window(w.id.clone(), W::Close)));
}
