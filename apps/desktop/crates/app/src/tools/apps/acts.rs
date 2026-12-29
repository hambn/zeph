//! What a key or a click does.

use crate::launcher::App;
use crate::launcher::act::start;
use engine::apps;
use host::Host;

/// An application, by itself, for one of its actions or with files.
pub fn launch(a: &mut App, host: &mut dyn Host, i: usize, action: Option<usize>, files: &[String]) {
    let p = a.world.apps[i].clone();
    let exec = action.and_then(|j| p.actions.get(j)).map_or(p.exec.clone(), |x| x.exec.clone());
    for l in apps::command_line(&p, &exec, files) {
        start(a, host, l, &p.dir);
    }
}
