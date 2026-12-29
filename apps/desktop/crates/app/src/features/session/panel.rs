use crate::features::session::power;
use crate::item::{Act, Details, Session, action};

/// Lock, sleep and the rest.
pub fn details(s: Session, d: &mut Details) {
    let p = power::power(s);
    d.about = p.about.into();
    let act = Act::Session(s);
    let act = if p.ask.is_empty() { act } else { Act::Confirm { ask: p.ask.into(), yes: p.name, act: Box::new(act) } };
    d.acts.push(action(p.glyph, p.name, "Enter", act));
}
