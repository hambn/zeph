use crate::item::{Act, Details, Row, action};
use crate::launcher::App;
use crate::ui::glyphs::Glyph;
use engine::time;
use host::Clip;

/// An application.
pub fn details(a: &App, i: usize, r: &Row, d: &mut Details) {
    let p = &a.world.apps[i];
    d.about = if p.comment.is_empty() { p.generic.clone() } else { p.comment.clone() };
    d.tags.push((Glyph::Apps, p.category.name().into(), None));
    let used = a.world.usage.last(&r.id);
    if used > 0 {
        d.tags.push((Glyph::Clock, format!("Used {}", time::ago(used, &a.world.zone)), None));
    }
    d.acts.push(action(Glyph::Open, "Open", "Enter", Act::Launch(i, None)));
    if let Some(w) = a.tools.windows.open.iter().find(|w| engine::apps::of_window(std::slice::from_ref(p), &w.app).is_some()) {
        d.acts.push(action(Glyph::Window, "Go to its window", "Ctrl+Enter", Act::Window(w.id.clone(), host::WindowAction::Activate)));
    }
    for (j, x) in p.actions.iter().enumerate() {
        d.acts.push(action(Glyph::Right, x.name.clone(), "", Act::Launch(i, Some(j))));
    }
    d.acts.push(action(Glyph::Copy, "Copy its command", "", Act::Copy(Clip::Text(p.exec.clone()))));
    // Applications of the Windows store have no file to show.
    if !p.file.as_os_str().is_empty() {
        d.acts.push(action(Glyph::Folder, if cfg!(windows) { "Show its program" } else { "Show its desktop file" }, "", Act::Reveal(vec![p.file.to_string_lossy().into_owned()])));
    }
    if used > 0 {
        d.acts.push(action(Glyph::Close, "Forget how often it is used", "", Act::Forget(r.id.clone())));
    }
}

/// One of the things an application can be opened to do.
pub fn action_details(a: &App, i: usize, j: usize, r: &Row, d: &mut Details) {
    d.about = a.world.apps[i].name.clone();
    d.acts.push(action(Glyph::Open, r.title.clone(), "Enter", Act::Launch(i, Some(j))));
}
