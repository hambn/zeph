//! What a key or a click does.

use crate::item::Act;
use crate::launcher::App;
use crate::launcher::act;
use engine::clips::Kind;
use host::{Clip, Host};
use std::sync::Arc;

/// What only the clipboard does, by the id of what was copied.
#[derive(Clone, Debug)]
pub enum ClipAct {
    Copy(u64),
    Delete(u64),
    Pin(u64),
    /// Delete all but the pinned.
    Clear,
}

pub fn run(a: &mut App, act: ClipAct, host: &mut dyn Host) {
    match act {
        ClipAct::Copy(id) => copy(a, host, id),
        ClipAct::Delete(id) => delete(a, id),
        ClipAct::Pin(id) => pin(a, id),
        ClipAct::Clear => clear(a),
    }
}

/// Copy something again, as what it was.
fn copy(a: &mut App, host: &mut dyn Host, id: u64) {
    let Some(c) = a.features.clipboard.clips.get(id).cloned() else { return };
    let clip = match c.kind {
        Kind::Files => Clip::Files(c.text.lines().map(String::from).collect()),
        Kind::Image => match std::fs::read(a.features.clipboard.clips.path(&c)) {
            Ok(d) => {
                let kind = if d.starts_with(b"\xff\xd8") { "image/jpeg" } else { "image/png" };
                Clip::Image(Arc::new(d), kind.into())
            }
            Err(e) => return a.tell(format!("The picture is gone: {e}")),
        },
        _ => Clip::Text(a.features.clipboard.clips.full(&c)),
    };
    act::run(a, Act::Copy(clip), host);
}

/// Forget one.
fn delete(a: &mut App, id: u64) {
    a.features.clipboard.clips.remove(id);
    a.features.clipboard.clips.save();
    let at = a.sel;
    a.rebuild(true);
    a.select(at.min(a.rows.len().max(1) - 1));
}

/// Keep it at the top, or no longer.
fn pin(a: &mut App, id: u64) {
    let on = a.features.clipboard.clips.pin(id);
    a.features.clipboard.clips.save();
    a.rebuild(true);
    a.tell(if on { "Pinned" } else { "Unpinned" });
}

/// All but the pinned.
fn clear(a: &mut App) {
    a.features.clipboard.clips.clear();
    a.features.clipboard.clips.save();
    a.rebuild(false);
}
