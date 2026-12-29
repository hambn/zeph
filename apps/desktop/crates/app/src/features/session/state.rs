//! Which of these the machine can do.

use crate::desk;
use crate::features::session::power::POWER;
use crate::launcher::App;
use crate::work::{Done, Lane};

#[derive(Default)]
pub struct State {
    /// Nothing until the machine has said so.
    pub able: Option<Vec<&'static str>>,
}

impl State {
    /// Whether the machine can do what this needs, as far as is known.
    pub fn can(&self, needs: &str) -> Option<bool> {
        if needs.is_empty() { Some(true) } else { self.able.as_ref().map(|v| v.contains(&needs)) }
    }

    /// Whether the machine said that it cannot do what is called this.
    pub fn cannot(&self, name: &str) -> bool {
        POWER.iter().any(|p| p.name == name && self.can(p.needs) == Some(false))
    }
}

impl App {
    pub fn ask_able(&mut self) {
        if self.features.session.able.is_none() {
            self.kit.work.run(Lane::Slow, || {
                let v = desk::system().able();
                Some(Box::new(move |a: &mut App| {
                    a.features.session.able = Some(v);
                    a.rebuild(true);
                }) as Done)
            });
        }
    }
}
