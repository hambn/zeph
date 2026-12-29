//! The rates of money, and where the clocks were moved to.

use crate::launcher::App;
use crate::prefs;
use crate::work::{Done, Lane};
use engine::net::Rates;

#[derive(Default)]
pub struct State {
    pub rates: Option<Rates>,
    /// Minutes the clocks were moved by hand.
    pub shift: i64,
}

impl State {
    pub fn load() -> State {
        State { rates: Rates::load(), ..State::default() }
    }
}

impl App {
    /// Ask for the rates of money. Only for a key or a click that asked for it.
    pub fn fetch_rates(&mut self) {
        self.waits = Some("Getting the rates…".into());
        self.kit.work.run(Lane::Slow, move || {
            let r = Rates::fetch();
            Some(Box::new(move |a: &mut App| { let r = r.map(|r| a.tools.convert.rates = Some(r)); a.arrived(r) }) as Done)
        });
    }
}

/// The money that amounts are turned into when none is named.
pub fn money(a: &App) -> String {
    match prefs::get(&a.world.set, "convert.money") {
        "Automatic" | "" => sys::money_of_region().unwrap_or_else(|| "USD".into()),
        m => m.to_string(),
    }
}
