//! What a key or a click does.

use crate::desk;
use crate::item::Session;
use crate::launcher::App;
use crate::launcher::act::ask;
use crate::tools::session::power;

/// Lock, sleep and the rest.
pub fn power(a: &mut App, s: Session) {
    a.want_hide = true;
    ask(a, move || desk::system().power(power::power(s).call));
}
