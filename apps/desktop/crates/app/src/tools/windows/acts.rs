//! What a key or a click does.

use crate::launcher::App;
use host::Host;

/// Switch to it, minimise it or close it.
pub fn window(a: &mut App, host: &mut dyn Host, id: String, w: host::WindowAction) {
    host.window(&id, w);
    a.want_hide = w == host::WindowAction::Activate;
}
