use crate::desk;
use crate::launcher::App;
use crate::launcher::act::ask;

/// End processes, or make them end.
pub fn end(a: &mut App, ids: &[i32], force: bool) {
    let n = if desk::pretending() { 0 } else { ids.iter().filter(|p| sys::end_process(**p, force)).count() };
    a.tell(if n == 0 { "It could not be ended".to_string() } else { format!("Ended {n} process{}", if n == 1 { "" } else { "es" }) });
    a.forget_processes();
    a.field.set("");
    a.rebuild(false);
}

pub fn brightness(a: &mut App, percent: u32) {
    ask(a, move || desk::system().brightness(percent));
    a.tell(format!("Brightness {percent}%"));
}
