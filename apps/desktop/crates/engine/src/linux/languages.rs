//! The names of languages, from the iso-codes package.

use crate::dirs;
use crate::json::Json;

/// Every language that has a code of two letters: its name and that code.
pub fn all() -> Vec<(String, String)> {
    let text = dirs::data().iter().find_map(|d| std::fs::read_to_string(d.join("iso-codes/json/iso_639-2.json")).ok());
    let Some(all) = text.and_then(|t| Json::read(&t)) else { return Vec::new() };
    let first = |name: &str| name.split([';', '(', ',']).next().unwrap_or("").trim().to_string();
    all.get("639-2").list().iter().map(|l| (first(l.get("name").str()), l.get("alpha_2").str().to_string())).filter(|l| !l.1.is_empty()).collect()
}
