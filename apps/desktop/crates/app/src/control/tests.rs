//! Clicks and keys, without a window.

use super::*;
use crate::desk;
use host::Key;

/// With one button and one field drawn, as a frame would leave them.
fn app() -> Option<ControlApp> {
    desk::pretend();
    let mut a = ControlApp::new(Fonts::load(None)?, std::sync::Arc::new(|| {}));
    let at = |x: f32| paint::canvas::rect(x, 0.0, 40.0, 20.0);
    a.hits = vec![(at(0.0), at(0.0), Hit::Close), (at(100.0), at(100.0), Hit::Find)];
    Some(a)
}

fn click(a: &mut ControlApp, from: f32, to: f32) {
    for e in [Event::Move(from, 5.0), Event::Press(Mouse::Left), Event::Move(to, 5.0), Event::Release(Mouse::Left)] {
        a.handle(e);
    }
}

fn key(a: &mut ControlApp, key: Key) {
    a.handle(Event::Key { key, letter: ' ', mods: Mods::default() });
}

#[test]
fn a_button_acts_where_it_is_let_go() {
    let Some(mut a) = app() else { return };
    click(&mut a, 5.0, 60.0);
    assert!(!a.want_close, "dragged off");
    click(&mut a, 60.0, 5.0);
    assert!(!a.want_close, "began beside it");
    click(&mut a, 5.0, 8.0);
    assert!(a.want_close);
}

#[test]
fn escape_leaves_the_window_open() {
    let Some(mut a) = app() else { return };
    click(&mut a, 105.0, 105.0);
    assert_eq!(a.typing.as_deref(), Some(FIND));
    for _ in 0..4 {
        key(&mut a, Key::Escape);
    }
    assert!(a.typing.is_none() && !a.want_close);
}

#[test]
fn escape_keeps_what_a_form_was_given() {
    let Some(mut a) = app() else { return };
    a.edit("add.address");
    a.field.set("somewhere");
    key(&mut a, Key::Escape);
    assert_eq!(a.text_of("add.address"), "somewhere");
}

#[test]
fn a_key_being_chosen_is_let_be() {
    let Some(mut a) = app() else { return };
    a.act(Do::Record("apps".into()));
    key(&mut a, Key::Escape);
    assert!(a.record.is_none() && !a.want_close, "Esc keeps what it was");
    a.act(Do::Record("apps".into()));
    a.act(Do::Record("apps".into()));
    assert!(a.record.is_none(), "a second click on it");
}

#[test]
fn tab_gets_past_two_that_do_the_same() {
    let Some(mut a) = app() else { return };
    let at = paint::canvas::rect(0.0, 0.0, 40.0, 20.0);
    a.hits = [Hit::Find, Hit::Do(Do::Quit), Hit::Do(Do::Default), Hit::Do(Do::Quit), Hit::Do(Do::Shortcuts)].map(|h| (at, at, h)).to_vec();
    for want in [Do::Quit, Do::Default, Do::Shortcuts] {
        key(&mut a, Key::Tab);
        assert_eq!(a.focus, Some(Hit::Do(want)));
    }
}

#[test]
fn a_question_waits_on_cancel() {
    let Some(mut a) = app() else { return };
    a.act(Do::Ask("Sure?".into(), "Remove", Box::new(Do::Quit)));
    key(&mut a, Key::Enter);
    assert!(a.menu.is_none() && !a.want_close, "Enter is Cancel");
}

#[test]
fn goes_back_and_forward() {
    let Some(mut a) = app() else { return };
    a.go(Nav::Data);
    a.go(Nav::Load);
    a.handle(Event::Press(Mouse::Back));
    assert_eq!(a.at, Nav::Data);
    a.handle(Event::Press(Mouse::Back));
    assert_eq!(a.at, Nav::Setup);
    a.handle(Event::Press(Mouse::Forward));
    assert_eq!(a.at, Nav::Data);
}

/// What the settings offer for the buttons of the first page.
fn buttons(a: &ControlApp) -> (Vec<String>, String) {
    let r = a.row_of(prefs::pref("home.buttons").unwrap());
    let Below::Many(_, v) = r.below else { panic!("a list") };
    (v, r.note)
}

#[test]
fn only_buttons_that_work_are_offered() {
    let Some(mut a) = app() else { return };
    a.set = Settings::read("");
    assert!(buttons(&a).0.contains(&"Sleep".into()), "not known yet");
    a.session.able = Some(vec!["Suspend", "Hibernate"]);
    let (v, note) = buttons(&a);
    assert!(v.contains(&"Sleep".into()) && v.contains(&"Hibernate".into()) && !note.contains("cannot sleep"));
    a.session.able = Some(vec!["Suspend"]);
    let (v, note) = buttons(&a);
    assert!(v.contains(&"Sleep".into()) && !v.contains(&"Hibernate".into()) && note.ends_with("This computer cannot hibernate"));
    a.session.able = Some(vec![]);
    let (v, note) = buttons(&a);
    assert!(!v.contains(&"Sleep".into()) && v.contains(&"Restart".into()) && note.ends_with("This computer cannot sleep or hibernate"));
}

#[test]
fn what_belongs_to_a_feature_that_is_off_is_not_offered() {
    let Some(mut a) = app() else { return };
    a.set = Settings::read("clipboard.on = no\nhome.list = What you copied\n");
    assert!(!buttons(&a).0.contains(&"Clipboard".into()));
    let warn = |a: &ControlApp| a.row_of(prefs::pref("home.list").unwrap()).warn;
    assert_eq!(warn(&a), "Clipboard is turned off, so the list holds recent things");
    a.set = Settings::read("home.list = What you copied\n");
    assert!(buttons(&a).0.contains(&"Clipboard".into()) && warn(&a).is_empty());
}

/// "All on" and "All off" leave alone what this computer cannot do.
#[test]
fn the_choice_for_another_computer_is_kept() {
    let Some(mut a) = app() else { return };
    a.session.able = Some(vec![]);
    let all = crate::launcher::home::buttons;
    a.set = Settings::read("home.buttons = Hibernate, Lock\n");
    assert_eq!(a.all_of("home.buttons", all, true), "Hibernate");
    let off = a.all_of("home.buttons", all, false);
    assert!(off.contains("Hibernate") && !off.contains("Sleep") && off.contains("Restart"), "{off}");
}
