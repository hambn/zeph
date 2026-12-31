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
fn what_belongs_to_a_tool_that_is_off_is_not_offered() {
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

#[test]
fn a_newer_version_goes_on_where_this_one_was() {
    let (Some(mut a), Some(mut b)) = (app(), app()) else { return };
    let pages = a.nav.clone();
    pages.iter().for_each(|n| a.go(*n));
    a.go(Nav::Prefs(a.pages.iter().position(|p| p.mode.is_some()).unwrap()));
    a.guide = true;
    a.travel(false);
    a.travel(true);
    a.travel(false);
    a.scroll.jump(120.5);
    a.floating = (900, 700);
    a.drafts.insert("add.address".into(), "somewhere\nelse".into());
    a.find.set("dark");
    a.news = News::Done;
    b.take_up(&a.left());
    assert_eq!((b.at, b.guide, &b.behind, &b.ahead), (a.at, a.guide, &a.behind, &a.ahead));
    assert!(b.ahead.iter().any(|p| p.1), "the guide too");
    assert_eq!((b.scroll.at, b.floating, &b.drafts, b.sought()), (120.5, (900, 700), &a.drafts, "dark".into()));
    assert!(matches!(b.news, News::Same) && b.say.is_none());
}

#[test]
fn words_of_another_version_do_no_harm() {
    let Some(mut a) = app() else { return };
    let at = a.at;
    for t in ["", "at", "at\x1fnowhere\x1escroll\x1fNaN\x1esize\x1e\x1fx\x1efind\x1edraft\x1fone", "size\x1f-4\x1f0"] {
        a.take_up(t);
    }
    assert!(a.at == at && a.scroll.at == 0.0 && a.floating.0 > 0);
}

#[test]
fn models_page_orders_downloaded_recommended_and_marketplace() {
    let Some(mut a) = app() else { return };
    // OCR, STT, and TTS are all off by default.
    assert!(!prefs::on(&Settings::default(), crate::models::OCR_ENABLED));
    assert!(!prefs::on(&Settings::default(), crate::models::STT_ENABLED));
    assert!(!prefs::on(&Settings::default(), crate::models::TTS_ENABLED));
    assert!(!prefs::modes(&Settings::default()).iter().any(|m| m.mode == Mode::Ocr));
    assert!(!prefs::modes(&Settings::default()).iter().any(|m| m.mode == Mode::Stt));

    // Models → OCR keeps Downloaded on top and Recommended below without redundant pill tags.
    a.set = Settings::read("models.ocr = yes\nmodels.stt = yes\nmodels.tts = yes\n");
    a.go(Nav::Models);
    let groups = a.groups();
    let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles[0], "Downloaded");
    assert!(titles.contains(&"Recommended"));
    let rec_i = titles.iter().position(|t| *t == "Recommended").unwrap();
    for r in &groups[rec_i].rows {
        assert_eq!(r.tag, "", "recommended list should not repeat the Recommended pill tag");
    }

    // Models → Speech to text recommends Telegram TinyASR packs by default.
    a.go(Nav::SttModels);
    let stt_groups = a.groups();
    assert_eq!(stt_groups[0].title, "Downloaded");
    assert!(stt_groups.iter().any(|g| g.title.contains("Telegram TinyASR")));
    assert!(stt_groups[1].rows.iter().any(|r| r.title.contains("TinyASR")));

    // Models → Text to speech recommends Piper neural voices.
    a.go(Nav::TtsModels);
    let tts_groups = a.groups();
    assert!(tts_groups.iter().any(|g|g.title=="Downloaded"));
    assert!(tts_groups.iter().flat_map(|g|&g.rows).any(|r|r.title.contains("Piper")));
    assert_eq!(a.named("models"),Some((Nav::Installed,false)));
    assert_eq!(a.named("discover"),Some((Nav::Browse,false)));
    assert!(a.nav.windows(3).any(|w|w==[Nav::Installed,Nav::Browse,Nav::Storage]));

    // Only offer voice downloads when synthesis is available.
    a.go(Nav::Browse);
    let filtered = a.filtered_browse();
    assert!(filtered.iter().any(|r| r.source == "Hugging Face" && r.kind == engine::models::STT));
    assert!(filtered.iter().any(|r| r.source == "Hugging Face" && r.kind == engine::models::OCR));
    assert_eq!(filtered.iter().any(|r| r.source == "Hugging Face" && r.kind == engine::models::TTS),crate::models::piper_available());

    // Disabling OCR/STT sleeps their model pages and hides them everywhere.
    a.set = Settings::read("models.ocr = no\nmodels.stt = no\nfiles.pictures = yes\nclipboard.ocr = yes\n");
    a.at = Nav::Models;
    assert!(a.sleeping(), "Models → OCR should sleep when globally disabled");
    a.at = Nav::SttModels;
    assert!(a.sleeping(), "Models → Speech to text should sleep when globally disabled");
    let files_i = a.pages.iter().position(|p| p.mode == Some(Mode::Files)).unwrap();
    a.at = Nav::Prefs(files_i);
    let fgroups = a.groups();
    assert_eq!(fgroups[2].title, "OCR");
    assert_eq!(fgroups[2].rows[0].title, "OCR is disabled");
}

#[test]
fn tool_pages_have_controls_section_and_clean_ocr_sections() {
    let Some(mut a) = app() else { return };
    for (i, page) in a.pages.iter().enumerate() {
        if page.mode.is_none() {
            continue;
        }
        a.at = Nav::Prefs(i);
        let groups = a.groups();
        assert_eq!(groups[0].title, "Controls", "{} should begin with Controls", page.name);
        let control_titles: Vec<&str> = groups[0].rows.iter().map(|r| r.title.as_str()).collect();
        assert!(control_titles.contains(&"Shortcut"), "{} missing Shortcut in Controls", page.name);
        assert!(control_titles.contains(&"Keywords"), "{} missing Keywords in Controls", page.name);
        assert!(control_titles.len() <= 3, "{} leaked non-control rows into Controls: {:?}", page.name, control_titles);
    }

    // Files: Controls, Search and indexing, and unified OCR section when OCR is enabled.
    let files_i = a.pages.iter().position(|p| p.mode == Some(Mode::Files)).unwrap();
    a.at = Nav::Prefs(files_i);
    a.set = Settings::read("models.ocr = yes\nfiles.pictures = no\n");
    let groups = a.groups();
    let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["Controls", "Search and indexing", "OCR"]);
    assert!(groups[1].rows.iter().all(|r| !r.title.contains("OCR")));
    assert_eq!(groups[2].rows.len(), 1);
    assert_eq!(groups[2].rows[0].title, "Search text with OCR");

    // When OCR is enabled on Files, all OCR options + models live inside the same OCR section.
    a.set = Settings::read("models.ocr = yes\nfiles.pictures = yes\n");
    let groups = a.groups();
    let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles[..3], ["Controls", "Search and indexing", "OCR"]);
    let ocr_titles: Vec<&str> = groups[2].rows.iter().map(|r| r.title.as_str()).collect();
    assert!(ocr_titles.contains(&"Search text with OCR"));
    assert!(ocr_titles.contains(&"When to run OCR"));
    assert!(ocr_titles.contains(&"File types for OCR"));
    assert!(ocr_titles.contains(&"Video frame sampling"));
    assert!(ocr_titles.len() >= 5, "models or manage row should live in the same OCR section: {:?}", ocr_titles);

    // Resources page exposes Idle (Unlimited default) and Active (Unlimited default) memory limits.
    a.at = Nav::Load;
    let load_groups = a.groups();
    let limits = load_groups.iter().find(|g| g.title == "Memory limits").expect("Memory limits section");
    let lim_titles: Vec<&str> = limits.rows.iter().map(|r| r.title.as_str()).collect();
    if cfg!(target_os="linux"){assert_eq!(lim_titles, ["Idle memory limit", "Active memory limit"]);}else{assert_eq!(lim_titles,["Not available"]);}
    assert_eq!(prefs::memory_bytes(&Settings::default(), "memory.idle"), None);
    assert_eq!(prefs::memory_bytes(&Settings::default(), "memory.active"), None);
    assert_eq!(prefs::get(&Settings::default(), "files.ocr_when"), "Only in Files");

    assert_eq!(prefs::get(&Settings::default(), "files.refresh"), "Only while in use");
    // Clipboard: Controls, History, and unified OCR section.
    let clip_i = a.pages.iter().position(|p| p.mode == Some(Mode::Clipboard)).unwrap();
    a.at = Nav::Prefs(clip_i);
    a.set = Settings::read("models.ocr = yes\nclipboard.ocr = yes\n");
    let groups = a.groups();
    let titles: Vec<&str> = groups.iter().map(|g| g.title.as_str()).collect();
    assert_eq!(titles, ["Controls", "History", "OCR"]);
    let clip_ocr: Vec<&str> = groups[2].rows.iter().map(|r| r.title.as_str()).collect();
    assert!(clip_ocr.contains(&"Search text with OCR"));
    assert!(clip_ocr.len() >= 2);
}

#[test]
fn general_pages_render_every_pref_in_named_sections() {
    let Some(mut a) = app() else { return };
    for (i, page) in a.pages.iter().enumerate() {
        if page.mode.is_some() {
            continue;
        }
        a.at = Nav::Prefs(i);
        let groups = a.groups();
        assert!(groups.iter().all(|g| !g.title.is_empty()), "{} should have named sections", page.name);
        let rendered: usize = groups.iter().map(|g| g.rows.len()).sum();
        assert_eq!(rendered, page.prefs.len(), "{} lost or duplicated prefs", page.name);
    }
}
