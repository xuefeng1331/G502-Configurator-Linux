//! How the app looks and what it remembers, in ~/.config/g502/settings.json, and the changelog.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::{Game, Macro};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Menu {
    Buttons,
    Dpi,
    Lights,
    Macros,
    Games,
}

impl Menu {
    pub const ALL: [Menu; 5] = [Menu::Buttons, Menu::Dpi, Menu::Lights, Menu::Macros, Menu::Games];

    pub fn name(self) -> &'static str {
        ["Buttons", "DPI", "Lights", "Macros", "Games"][self as usize]
    }
    /// DPI, Macros and Games share the bottom.
    pub fn at_bottom(self) -> bool {
        !matches!(self, Menu::Buttons | Menu::Lights)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Moves {
    System,
    Full,
    Less,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub accent: usize,
    pub ground: usize,
    pub moves: Moves,
    /// Percent.
    pub size: u16,
    /// Which menus the bar offers.
    pub bar: [bool; 5],
    pub reopen: bool,
    /// Oldest first.
    pub open: Vec<Menu>,
    pub all_labels: bool,
    /// The last version whose changes were looked at.
    pub seen: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { accent: 0, ground: 0, moves: Moves::System, size: 100, bar: [true; 5], reopen: true, open: Vec::new(), all_labels: false, seen: VERSION.into() }
    }
}

pub const SIZES: [u16; 4] = [90, 100, 110, 125];

fn file(name: &str) -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("g502").join(name))
}

/// Written beside the old file first, so a crash can't leave half of it.
fn write(name: &str, what: &impl Serialize) -> Result<(), String> {
    let file = file(name).ok_or("no home folder")?;
    let new = file.with_extension("new");
    let text = serde_json::to_string_pretty(what).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(file.parent().ok_or("no home folder")?).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, &file)).map_err(|e| e.to_string())
}

/// What the mouse has no room for: the macros' names, those no button plays, and the games.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub macros: Vec<Macro>,
    pub games: Vec<Game>,
    pub by_game: bool,
}

impl State {
    /// A file that can't be read is kept under another name, not written over.
    pub fn load() -> State {
        let Some(file) = file("state.json") else { return State::default() };
        let Ok(text) = std::fs::read_to_string(&file) else { return State::default() };
        serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("g502: {}: {e}", file.display());
            let _ = std::fs::rename(&file, file.with_extension("broken"));
            State::default()
        })
    }
    pub fn save(&self) -> Result<(), String> {
        write("state.json", self)
    }
}

impl Settings {
    /// Anything missing, unreadable or out of range falls back to what the app starts with.
    pub fn parse(text: &str) -> Settings {
        let mut s: Settings = serde_json::from_str(text).unwrap_or_default();
        s.accent = s.accent.min(crate::ui::ACCENTS.len());
        s.ground = s.ground.min(crate::ui::GROUNDS.len() - 1);
        if !SIZES.contains(&s.size) {
            s.size = 100;
        }
        if !s.reopen {
            s.open.clear();
        }
        let bar = s.bar;
        s.open.retain(|&m| bar[m as usize]);
        s
    }

    pub fn load() -> Settings {
        file("settings.json").and_then(|f| std::fs::read_to_string(f).ok()).map_or_else(Settings::default, |t| Settings::parse(&t))
    }

    pub fn save(&self) -> Result<(), String> {
        write("settings.json", self)
    }
}

pub struct Release {
    pub version: String,
    pub date: String,
    /// "Added", and what was.
    pub parts: Vec<(String, Vec<String>)>,
}

pub fn releases() -> Vec<Release> {
    let mut out: Vec<Release> = Vec::new();
    for line in CHANGELOG.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            let (version, date) = h.split_once(" - ").unwrap_or((h, ""));
            out.push(Release { version: version.trim().into(), date: date.trim().into(), parts: Vec::new() });
        } else if let (Some(r), Some(h)) = (out.last_mut(), line.strip_prefix("### ")) {
            r.parts.push((h.into(), Vec::new()));
        } else if let (Some(p), Some(item)) = (out.last_mut().and_then(|r| r.parts.last_mut()), line.strip_prefix("- ")) {
            p.1.push(item.into());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_or_old_settings_still_open_the_app() {
        assert_eq!(Settings::parse("not json"), Settings::default());
        let s = Settings::parse(r#"{"accent":99,"ground":99,"size":7,"open":["Dpi"],"bar":[true,false,true,true,true],"new":1}"#);
        assert_eq!((s.size, s.open.len()), (100, 0), "a menu the bar hides isn't opened");
        assert!(s.ground < crate::ui::GROUNDS.len());
        assert!(Settings::parse(r#"{"reopen":false,"open":["Dpi"]}"#).open.is_empty());
    }

    #[test]
    fn the_changelog_starts_with_this_version() {
        let r = releases();
        assert_eq!(r[0].version, VERSION);
        assert!(r.iter().all(|r| !r.date.is_empty() && !r.parts.is_empty() && r.parts.iter().all(|p| !p.1.is_empty())));
    }
}
