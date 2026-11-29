use rdev::Key;
use serde::{Deserialize, Serialize};
use std::{io::Write, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Hotkey {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: String,
}
impl Default for Hotkey {
    fn default() -> Self {
        Self {
            control: true,
            alt: true,
            shift: false,
            super_key: false,
            key: "PrintScreen".into(),
        }
    }
}
impl Hotkey {
    pub fn parse(value: &str) -> Result<Self, String> {
        let mut result = Self {
            control: false,
            alt: false,
            shift: false,
            super_key: false,
            key: String::new(),
        };
        let pieces = value
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        if pieces.len() < 2 {
            return Err("Use one or more modifiers and a key, such as Ctrl+Alt+PrintScreen".into());
        }
        for part in &pieces[..pieces.len() - 1] {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" if !result.control => result.control = true,
                "alt" if !result.alt => result.alt = true,
                "shift" if !result.shift => result.shift = true,
                "super" | "meta" | "win" if !result.super_key => result.super_key = true,
                _ => return Err(format!("Unknown or repeated hotkey modifier: {part}")),
            }
        }
        if !result.control && !result.alt && !result.shift && !result.super_key {
            return Err("A global shortcut must include at least one modifier".into());
        }
        result.key = canonical_key(pieces[pieces.len() - 1])
            .ok_or_else(|| format!("Unsupported hotkey key: {}", pieces[pieces.len() - 1]))?;
        Ok(result)
    }
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if self.control {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(&self.key);
        parts.join("+")
    }
    pub fn matches_key(&self, key: Key) -> bool {
        key_name(key).as_deref() == Some(self.key.as_str())
    }
    pub fn matches(
        &self,
        key: Key,
        control: bool,
        alt: bool,
        shift: bool,
        super_key: bool,
    ) -> bool {
        control == self.control
            && alt == self.alt
            && shift == self.shift
            && super_key == self.super_key
            && key_name(key).as_deref() == Some(self.key.as_str())
    }
    pub fn load() -> Result<Self, String> {
        let path = settings_path().ok_or("The Linux configuration directory is unavailable")?;
        match std::fs::read(path) {
            Ok(bytes) => {
                let hotkey: Self =
                    serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
                Self::parse(&hotkey.label())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let path = settings_path().ok_or("The Linux configuration directory is unavailable")?;
        let parent = path
            .parent()
            .ok_or("The Linux configuration directory is unavailable")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        file.write_all(&serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        file.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        file.persist(path).map_err(|error| error.to_string())?;
        Ok(())
    }
}
fn settings_path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|root| root.join("Snip2Phone/hotkey.json"))
}
fn canonical_key(input: &str) -> Option<String> {
    let key = input.trim();
    let lower = key.to_ascii_lowercase();
    if lower == "printscreen" || lower == "print" {
        return Some("PrintScreen".into());
    }
    if lower.len() == 1 {
        let c = lower.chars().next()?;
        if c.is_ascii_alphabetic() {
            return Some(c.to_ascii_uppercase().to_string());
        }
        if c.is_ascii_digit() {
            return Some(c.to_string());
        }
    }
    if let Some(value) = lower
        .strip_prefix('f')
        .and_then(|digits| digits.parse::<u8>().ok())
        .filter(|value| (1..=12).contains(value))
    {
        return Some(format!("F{value}"));
    }
    match lower.as_str() {
        "space" => Some("Space".into()),
        "escape" | "esc" => Some("Escape".into()),
        "tab" => Some("Tab".into()),
        "enter" | "return" => Some("Return".into()),
        "insert" => Some("Insert".into()),
        "delete" => Some("Delete".into()),
        "home" => Some("Home".into()),
        "end" => Some("End".into()),
        "pageup" => Some("PageUp".into()),
        "pagedown" => Some("PageDown".into()),
        "up" | "uparrow" => Some("UpArrow".into()),
        "down" | "downarrow" => Some("DownArrow".into()),
        "left" | "leftarrow" => Some("LeftArrow".into()),
        "right" | "rightarrow" => Some("RightArrow".into()),
        _ => None,
    }
}
fn key_name(key: Key) -> Option<String> {
    let debug = format!("{key:?}");
    if debug == "PrintScreen" {
        return Some(debug);
    }
    if let Some(rest) = debug.strip_prefix("Key") {
        return Some(rest.into());
    }
    if let Some(rest) = debug.strip_prefix("Num") {
        return Some(rest.into());
    }
    canonical_key(&debug)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_keys_round_trip_to_rdev_variants() {
        let hotkey = Hotkey::parse("Ctrl+Up").unwrap();
        assert_eq!(hotkey.key, "UpArrow");
        assert!(hotkey.matches(Key::UpArrow, true, false, false, false));
    }

    #[test]
    fn configured_shortcuts_parse_canonicalize_and_match_key_chords() {
        let hotkey = Hotkey::parse("control + alt + Print").unwrap();
        assert_eq!(hotkey.label(), "Ctrl+Alt+PrintScreen");
        assert!(hotkey.matches(Key::PrintScreen, true, true, false, false));
        assert!(!hotkey.matches(Key::PrintScreen, true, false, false, false));
    }
    #[test]
    fn hotkey_requires_a_modifier_and_known_key() {
        assert!(Hotkey::parse("PrintScreen").is_err());
        assert!(Hotkey::parse("Ctrl+UnknownKey").is_err());
        assert!(Hotkey::parse("Ctrl+Ctrl+A").is_err());
    }
}
