//! Windows as a whole, as Zeph asks for it.

use crate::windows::services::{files, looks, media, panels, picker, power, processes, screen, sound};
use crate::windows::shortcuts::Keys;
use host::system::Panel;
use host::keys::Shortcuts;
use host::system::{AudioSource, Capture, Figures, Outcome, Player, Processes, Stream, System};
use std::path::Path;
use std::time::SystemTime;

/// The door of the launcher that waits, which holds the keys.
pub const LAUNCHER: &str = "Zeph.Door";

pub struct Windows;

impl System for Windows {
    fn players(&self) -> Vec<Player> {
        media::players()
    }

    fn media(&self, player: &str, what: &str) -> Outcome {
        media::media(player, what)
    }

    fn streams(&self) -> (Vec<Stream>, Vec<Stream>) {
        sound::ask()
    }

    fn sound(&self, stream: u32, now: f64, what: &str) -> Outcome {
        sound::turn(stream, now, what)
    }

    fn play(&self, file: &Path) -> Outcome {
        sound::play(file)
    }

    fn speaks(&self) -> bool {
        sound::speaks()
    }

    fn speak(&self, language: &str, text: &str) -> Outcome {
        sound::speak(language, text)
    }

    fn able(&self) -> Vec<&'static str> {
        power::able()
    }

    fn power(&self, what: &str) -> Outcome {
        power::power(what)
    }

    fn brightness(&self, percent: u32) -> Outcome {
        screen::brightness(percent)
    }

    fn processes(&self) -> Processes {
        processes::processes()
    }

    fn figures(&self, pid: i32) -> Option<Figures> {
        processes::figures(pid)
    }

    fn preview(&self, window: &str) -> Option<(usize, usize, Vec<u32>)> {
        screen::preview(window)
    }

    fn reveal(&self, paths: &[String], _token: &str) -> bool {
        files::reveal(paths)
    }

    fn pick_color(&self) -> Outcome<Option<u32>> {
        picker::pick()
    }

    fn capture_screen(&self) -> Outcome<Option<Capture>> {
        screen::capture_screen()
    }

    fn audio_sources(&self) -> Vec<AudioSource> {
        sound::audio_sources()
    }

    fn type_text(&self, text: &str) -> Outcome {
        sound::type_text(text)
    }

    fn accent(&self) -> Option<u32> {
        looks::accent()
    }

    fn window_colors(&self) -> Option<(u32, u32)> {
        looks::window_colors()
    }

    fn animations(&self) -> bool {
        looks::animations()
    }

    fn has_panels(&self) -> bool {
        true
    }

    fn panels_stamp(&self) -> Option<SystemTime> {
        panels::stamp()
    }

    fn panels(&self) -> Vec<Panel> {
        panels::panels()
    }

    fn shortcuts(&self) -> Option<Box<dyn Shortcuts>> {
        Some(Box::new(Keys(LAUNCHER)))
    }
}
