//! The buttons in the corner.

use crate::item::{Act, Icon, Mode, Row, Session, What, action};
use crate::launcher::App;
use crate::launcher::rows::row;
use crate::prefs;
use crate::tools::session;
use crate::ui::glyphs::Glyph;
use crate::ui::kit::TEXT;

/// The buttons there can be, in their order.
pub fn buttons() -> Vec<String> {
    ["Account", "Lock", "Sleep", "Hibernate", "Restart", "Shut down", "Log out", "Clipboard", "Settings", "Help"].map(String::from).into()
}

/// The session and what else was chosen, as buttons.
pub(super) fn corner(a: &App) -> Vec<Row> {
    // A button that is there from the start should not come late, so it only
    // goes once the machine said that it cannot.
    let does = |s: Session| {
        let p = session::power::power(s);
        let act = Act::Session(s);
        action(p.glyph, p.name, "Enter", if p.ask.is_empty() { act } else { Act::Confirm { ask: p.ask.into(), yes: p.name, act: Box::new(act) } })
    };
    buttons().into_iter().filter(|n| !prefs::off(&a.world.set, "home.buttons", n) && !a.tools.session.cannot(n)).filter_map(|n| {
        let act = match &*n {
            "Account" => {
                let mut all = vec![does(Session::Lock), does(Session::SwitchUser), does(Session::LogOut)];
                all.iter_mut().for_each(|x| x.key = "");
                action(Glyph::User, "Account", "Enter", Act::Menu(all))
            }
            "Lock" => does(Session::Lock),
            "Sleep" => does(Session::Sleep),
            "Hibernate" => does(Session::Hibernate),
            "Restart" => does(Session::Restart),
            "Shut down" => does(Session::ShutDown),
            "Log out" => does(Session::LogOut),
            "Clipboard" if a.world.has(Mode::Clipboard) => action(Glyph::Clipboard, "Clipboard", "Enter", Act::Enter(Mode::Clipboard)),
            "Settings" => action(Glyph::Gear, "Settings", "Enter", Act::Settings(String::new())),
            "Help" => action(Glyph::Help, "Help", "Enter", Act::Enter(Mode::Help)),
            _ => return None,
        };
        let g = if n == "Sleep" { Glyph::Sleep } else { act.glyph };
        Some(row(format!("corner:{}", n.to_lowercase()), Icon::Line(g, TEXT), n, "", What::Idea(vec![act])))
    }).collect()
}
