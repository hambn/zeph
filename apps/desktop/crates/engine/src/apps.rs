//! Installed applications, and how they are started.

use crate::icons;
pub use crate::os::apps::{command_line, find_program, load, opener, runs, shell, split, stamp, start, terminal};
#[cfg(windows)]
pub use crate::os::apps::{leads_to, run};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The desktop file's name without its ending.
    pub id: String,
    pub name: String,
    pub generic: String,
    pub comment: String,
    pub keywords: String,
    pub icon: String,
    pub exec: String,
    pub dir: String,
    pub file: PathBuf,
    pub terminal: bool,
    pub category: Category,
    /// All that its file names, as written there.
    pub categories: String,
    pub mimes: Vec<String>,
    pub actions: Vec<Action>,
    pub hidden: bool,
    pub wm_class: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Action {
    pub name: String,
    pub exec: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Category {
    Internet,
    Office,
    Media,
    Graphics,
    Games,
    Development,
    Education,
    System,
    Settings,
    #[default]
    Utilities,
}

impl Category {
    pub const ALL: [Category; 10] = [
        Category::Internet,
        Category::Office,
        Category::Media,
        Category::Graphics,
        Category::Games,
        Category::Development,
        Category::Education,
        Category::System,
        Category::Settings,
        Category::Utilities,
    ];
    pub fn name(self) -> &'static str {
        ["Internet", "Office", "Media", "Graphics", "Games", "Development", "Education", "System", "Settings", "Utilities"][self as usize]
    }

}

impl App {
    /// Whether its file puts it under this word: "Audio", "Telephony".
    pub fn is(&self, category: &str) -> bool {
        self.categories.split(';').any(|c| c == category)
    }
}

/// The application a window belongs to.
pub fn of_window<'a>(apps: &'a [App], class: &str) -> Option<&'a App> {
    let c = class.to_lowercase();
    if c.is_empty() {
        return None;
    }
    apps.iter()
        .find(|a| a.id.eq_ignore_ascii_case(&c))
        .or_else(|| apps.iter().find(|a| a.wm_class.eq_ignore_ascii_case(&c)))
        .or_else(|| apps.iter().find(|a| a.id.to_lowercase().rsplit('.').next() == Some(&c) || a.name.to_lowercase() == c))
}

pub fn icon_path(app: &App, size: u32) -> Option<PathBuf> {
    icons::find(&app.icon, size).or_else(|| icons::find("application-x-executable", size))
}
