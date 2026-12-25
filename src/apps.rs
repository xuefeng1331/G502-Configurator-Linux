//! The apps that are installed, for the list a button can open one from.

use std::path::PathBuf;

/// Name and command, by name.
pub fn installed() -> Vec<(String, String)> {
    let mut folders: Vec<PathBuf> = dirs::data_dir().into_iter().collect();
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    folders.extend(std::env::split_paths(if system.is_empty() { "/usr/local/share:/usr/share" } else { &system }));
    let mut all: Vec<(String, String)> = Vec::new();
    for f in folders.iter().filter_map(|d| std::fs::read_dir(d.join("applications")).ok()).flatten().flatten() {
        if let Some(app) = std::fs::read_to_string(f.path()).ok().and_then(|t| parse(&t))
            && !all.iter().any(|a| a.0 == app.0)
        {
            all.push(app);
        }
    }
    all.sort_by_key(|a| a.0.to_lowercase());
    all
}

fn parse(text: &str) -> Option<(String, String)> {
    let entry = text.split("[Desktop Entry]").nth(1)?.split("\n[").next()?;
    let get = |key: &str| entry.lines().find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim()));
    // One that needs a terminal wouldn't show.
    if get("Type") != Some("Application") || ["NoDisplay", "Hidden", "Terminal"].iter().any(|k| get(k) == Some("true")) {
        return None;
    }
    // %u and the like stand for files to open.
    let run: Vec<&str> = get("Exec")?.split_whitespace().filter(|w| !(w.len() == 2 && w.starts_with('%'))).collect();
    let run = run.join(" ").replace("%%", "%");
    let run = run.trim_end_matches(" @@u @@").trim_end_matches(" @@ @@").to_string();
    (!run.is_empty()).then(|| (get("Name").unwrap_or(&run).to_string(), run))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_opened_is_listed() {
        let app = "[Desktop Entry]\nType=Application\nName=Discord\nName[vi]=X\nExec=/usr/bin/discord --a=100%% %U\n[Desktop Action b]\nName=No\nExec=no\n";
        assert_eq!(parse(app), Some(("Discord".into(), "/usr/bin/discord --a=100%".into())));
        for extra in ["NoDisplay=true", "Terminal=true"] {
            assert_eq!(parse(&app.replace("Name=Discord", &format!("Name=D\n{extra}"))), None);
        }
        assert_eq!(parse("[Desktop Entry]\nType=Link\nExec=x"), None);
        assert_eq!(parse(""), None);
    }
}
