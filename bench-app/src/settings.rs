//! What the window keeps between starts (UI-25, D104): the theme, in `settings.txt` in the app's data
//! folder (`fetch::data_dir`), one `key = value` per line. Unknown lines are ignored, so later versions can
//! add keys; a missing or unreadable file means the defaults.

use std::path::{Path, PathBuf};

/// `settings.txt` in the app's data folder; `None` where the system has none.
pub fn path() -> Option<PathBuf> {
    otfft_bench_core::fetch::data_dir().map(|d| d.join("settings.txt"))
}

/// The theme named in the text of a settings file, if any.
pub fn parse_theme(text: &str) -> Option<egui::ThemePreference> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "theme" {
            return None;
        }
        match value.trim() {
            "system" => Some(egui::ThemePreference::System),
            "light" => Some(egui::ThemePreference::Light),
            "dark" => Some(egui::ThemePreference::Dark),
            _ => None,
        }
    })
}

/// The settings file's text with `theme` set: other lines are kept as they are.
pub fn with_theme(text: &str, theme: egui::ThemePreference) -> String {
    let value = match theme {
        egui::ThemePreference::System => "system",
        egui::ThemePreference::Light => "light",
        egui::ThemePreference::Dark => "dark",
    };
    let mut out: String = text
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != "theme"))
        .map(|l| format!("{l}\n"))
        .collect();
    out.push_str(&format!("theme = {value}\n"));
    out
}

/// The theme kept in `file`, if there is one.
pub fn load_theme(file: &Path) -> Option<egui::ThemePreference> {
    parse_theme(&std::fs::read_to_string(file).ok()?)
}

/// Keeps `theme` in `file`, creating its folder; an error is only reported, the window goes on.
pub fn save_theme(file: &Path, theme: egui::ThemePreference) -> std::io::Result<()> {
    let old = std::fs::read_to_string(file).unwrap_or_default();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, with_theme(&old, theme))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::ThemePreference::{Dark, Light, System};

    #[test]
    fn the_theme_is_read_from_its_line_and_anything_else_is_ignored() {
        assert_eq!(parse_theme("theme = dark\n"), Some(Dark));
        assert_eq!(parse_theme("other = 1\n  theme=light  \n"), Some(Light));
        assert_eq!(parse_theme("theme = system"), Some(System));
        assert_eq!(parse_theme("theme = purple\n"), None);
        assert_eq!(parse_theme(""), None);
        assert_eq!(parse_theme("no equals sign\n"), None);
    }

    #[test]
    fn setting_the_theme_keeps_the_other_lines_and_has_one_theme_line() {
        let t = with_theme("other = 1\ntheme = dark\n", Light);
        assert_eq!(t, "other = 1\ntheme = light\n");
        assert_eq!(parse_theme(&t), Some(Light));
        assert_eq!(with_theme("", System), "theme = system\n");
    }

    #[test]
    fn a_theme_saved_to_a_file_is_loaded_again() {
        let dir = std::env::temp_dir().join(format!("otfft-bench-settings-{}", std::process::id()));
        let file = dir.join("sub").join("settings.txt");
        assert_eq!(load_theme(&file), None, "no file yet");
        save_theme(&file, Dark).unwrap();
        assert_eq!(load_theme(&file), Some(Dark));
        save_theme(&file, Light).unwrap();
        assert_eq!(load_theme(&file), Some(Light));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
