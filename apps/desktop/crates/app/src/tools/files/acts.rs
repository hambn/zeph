//! What a key or a click does.

use crate::desk;
use crate::item::Act;
use crate::launcher::App;
use crate::launcher::act::{run, start};
use crate::tools::apps;
use engine::files::BIN;
use engine::{apps as programs, dirs, files, mime};
use host::Host;

/// Each with its own default application, several at once where it can.
pub fn open(a: &mut App, host: &mut dyn Host, paths: Vec<String>) {
    let mut groups: Vec<(Option<usize>, Vec<String>)> = Vec::new();
    for p in paths {
        let dir = std::path::Path::new(&p).is_dir();
        let o = mime::opener(&a.world.apps, &p, dir).and_then(|o| a.world.apps.iter().position(|x| x.id == o.id));
        match groups.iter_mut().find(|g| g.0 == o) {
            Some(g) => g.1.push(p),
            None => groups.push((o, vec![p])),
        }
    }
    for (o, files) in groups {
        match o {
            Some(i) => apps::acts::launch(a, host, i, None, &files),
            None => files.into_iter().for_each(|f| start(a, host, programs::opener(&f), "")),
        }
    }
}

/// Into the trash, and out of the lists.
pub fn trash(a: &mut App, v: Vec<String>) {
    let mut bad = None;
    for p in &v {
        if let Err(e) = files::trash(p) {
            bad = Some(e);
        }
    }
    let found = &mut a.tools.files.found;
    // So many of the first ones stay.
    found.sure = found.files.iter().take(found.sure).filter(|i| !v.contains(&i.path)).count();
    found.files.retain(|i| !v.contains(&i.path));
    found.details.retain(|h| !v.contains(&h.item.path));
    a.tools.files.inside.retain(|h| !v.contains(&h.item.path));
    a.tools.files.recent.retain(|i| !v.contains(&i.0.path));
    match bad {
        Some(e) => a.tell(format!("Could not move it: {e}")),
        None => a.tell(if v.len() > 1 { format!("Moved {} items to the {BIN}", v.len()) } else { format!("Moved to the {BIN}") }),
    }
    a.facts = None;
    a.picks.clear();
    a.rebuild(true);
}

pub fn empty_trash(a: &mut App) {
    let can = desk::pretending() || files::empty_trash();
    a.tell(if can { format!("Emptying the {BIN}") } else { format!("There is no program here that empties the {BIN}") });
}

/// Show files in the file manager with them selected.
pub fn reveal(a: &mut App, host: &mut dyn Host, paths: Vec<String>) {
    let token = host.focus_token().unwrap_or_default();
    if desk::system().reveal(&paths, &token) {
        a.want_hide = true;
    } else if let Some(p) = paths.first() {
        run(a, Act::Open(vec![dirs::above(p)]), host);
    }
}
