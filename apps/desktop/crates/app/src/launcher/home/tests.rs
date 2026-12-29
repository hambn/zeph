//! What stands on the first page of a new computer, and how it changes.

use super::{ALL_W, build};
use crate::launcher::App;
use crate::launcher::view::{self, Cell};
use engine::files::{Item, Place};
use engine::settings::Settings;
use engine::time;
use paint::text::Fonts;

/// A computer where nothing was used yet, with these settings.
fn fresh(set: &str) -> Option<App> {
    crate::desk::pretend();
    let mut a = App::new(Fonts::load(None)?, std::sync::Arc::new(|| {}));
    a.world.set = Settings::read(set);
    a.world.modes = crate::prefs::modes(&a.world.set);
    (a.world.usage, a.tools.files.recent, a.tools.windows.open) = Default::default();
    a.tools.library.kept.clear();
    a.tools.system.panels.clear();
    a.tools.files.places = ["Home", "Documents", "Downloads", "Music"].map(|n| Place { name: n.into(), path: format!("/nowhere/{n}"), icon: "folder" }).into();
    a.world.apps = (0..40).map(|i| engine::apps::App { id: format!("app{i}"), name: format!("App {i}"), ..Default::default() }).collect();
    a.rebuild(false);
    Some(a)
}

fn list(a: &App) -> Vec<&str> {
    a.list.rows[..a.list.parts.recent].iter().map(|r| r.title.as_str()).collect()
}

fn heads(a: &App) -> Vec<&str> {
    a.list.heads.iter().map(|h| h.1.as_str()).collect()
}

/// Files as Explorer or the desktop keeps them, the newest first.
fn opened(a: &mut App, n: u64) {
    a.tools.files.recent = (0..n).map(|i| (Item::new(format!("/nowhere/{i}.txt"), false), time::now() - i * 60)).collect();
    a.rebuild(false);
}

#[test]
fn a_new_computer_has_two_columns() {
    for (set, side) in [("", 0.0), ("home.layout = Mirrored", ALL_W - view::LIST)] {
        let Some(a) = fresh(set) else { return };
        assert_eq!(list(&a), ["Home", "Documents", "Downloads", "Music"], "{set}");
        assert_eq!(heads(&a)[..2], ["Places", "Suggestions"]);
        assert!(a.list.rows[..4].iter().all(|r| r.side.is_empty()), "no times for what was not used");
        assert!(a.list.spots[..4].iter().all(|s| s.r.x == side && s.r.w == view::LIST));
        assert!(a.list.parts.side().is_some_and(|s| s.w < ALL_W / 1.5), "the panel leaves room for it");
    }
}

#[test]
fn the_list_can_still_be_left_out() {
    let Some(a) = fresh("home.recent = no") else { return };
    assert_eq!(a.list.parts.recent, 0);
    assert_eq!(a.list.parts.side().map(|s| s.w), Some(ALL_W));
}

#[test]
fn recent_things_take_the_place() {
    let Some(mut a) = fresh("") else { return };
    opened(&mut a, 2);
    assert_eq!(list(&a), ["0.txt", "1.txt", "Home", "Documents", "Downloads", "Music"]);
    assert_eq!(heads(&a)[..2], ["Recent", "Places"]);
    let y = |i: usize| a.list.spots[i].r.y;
    assert!(y(1) - y(0) == view::ROW && y(2) - y(1) > view::ROW + 20.0, "room for the second title");
    for n in 0..14 {
        opened(&mut a, n);
        let last = a.list.spots[a.list.parts.recent - 1].r;
        assert!(last.bottom() <= a.list.parts.high, "{n} fit");
    }
    assert!(!heads(&a).contains(&"Places") && a.list.parts.recent == 10);
}

#[test]
fn nothing_is_there_twice() {
    for set in ["", "home.layout = Mirrored", "home.kinds = Folders", "home.layout = Mirrored\nhome.kinds = Folders\nhome.icons = Small"] {
        let Some(mut a) = fresh(set) else { return };
        for n in [0, 3] {
            opened(&mut a, n);
            let mut ids: Vec<&str> = a.list.rows.iter().map(|r| r.id.as_str()).collect();
            let all = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), all, "{set}, {n} recent");
        }
    }
}

#[test]
fn what_fills_the_list_can_be_chosen() {
    let Some(a) = fresh("home.kinds = Folders\nhome.count = 6") else { return };
    assert_eq!((heads(&a)[0], a.list.parts.recent), ("Applications", 6));
    let Some(a) = fresh("home.never = Music, Home") else { return };
    assert_eq!(list(&a), ["Documents", "Downloads"]);
    let Some(a) = fresh("home.kinds = Folders, Applications") else { return };
    assert_eq!(a.list.parts.recent, 0);
    let Some(a) = fresh("home.list = Library") else { return };
    assert_eq!(heads(&a)[0], "Places", "a library with nothing in it");
}

#[test]
fn stacked_stays_across() {
    let Some(a) = fresh("home.layout = Stacked") else { return };
    assert_eq!(a.list.parts.recent, 0);
    let (rows, parts) = build(&a);
    assert!(rows.0.len() > parts.tiles && a.list.spots[0].kind == Cell::Tile);
}

/// The buttons in the corner, by whether the computer can.
#[test]
fn only_what_the_computer_can_do_is_in_the_corner() {
    let Some(mut a) = fresh("home.buttons = Lock") else { return };
    let mut there = |able: Option<Vec<&'static str>>| {
        a.tools.session.able = able;
        a.rebuild(false);
        ["corner:sleep", "corner:hibernate"].map(|id| a.list.rows.iter().any(|r| r.id == id))
    };
    assert_eq!(there(None), [true, true], "not known yet");
    assert_eq!(there(Some(vec!["Suspend"])), [true, false]);
    assert_eq!(there(Some(vec![])), [false, false]);
}
