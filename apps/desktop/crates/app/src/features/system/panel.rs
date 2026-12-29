use crate::item::{Act, Details, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use host::Clip;

/// A page of the system’s settings.
pub fn details(a: &App, i: usize, d: &mut Details) {
    let p = &a.features.system.panels[i];
    d.about = p.about.clone();
    d.tags.push((Glyph::Sliders, p.group.clone(), None));
    d.acts.push(action(Glyph::Open, "Open", "Enter", Act::Panel(i)));
    d.acts.push(action(Glyph::Copy, "Copy its command", "", Act::Copy(Clip::Text(p.line.join(" ")))));
}

/// What runs under one name.
pub fn process(name: &str, ids: &[i32], size: u64, d: &mut Details) {
    d.title = name.to_string();
    d.facts.push(("Processes".into(), ids.len().to_string()));
    d.facts.push(("Memory".into(), engine::files::size(size)));
    for (force, n, key) in [(false, "End", "Enter"), (true, "Force to end", "Ctrl+Enter")] {
        let ask = if force { format!("Force {name} to end? What is not saved is lost.") } else { format!("End {name}?") };
        d.acts.push(action(Glyph::Close, n, key, Act::Confirm { ask, yes: n, act: Box::new(Act::Kill(ids.to_vec(), force)) }));
    }
}
