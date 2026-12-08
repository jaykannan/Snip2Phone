use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub folder: Option<PathBuf>,
    pub folder_link: Option<String>,
    pub delete_on_close: bool,
    pub delete_after_timeout: bool,
    pub timeout_minutes: u64,
    pub stop_sharing_when_idle: bool,
    pub share_idle_minutes: u64,
    pub receive_snip_folder: Option<PathBuf>,
    pub receive_tool_folder: Option<PathBuf>,
    #[cfg(windows)]
    pub tool2phone_enabled: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: None,
            folder_link: None,
            delete_on_close: true,
            delete_after_timeout: true,
            timeout_minutes: 15,
            stop_sharing_when_idle: true,
            share_idle_minutes: 5,
            receive_snip_folder: None,
            receive_tool_folder: None,
            #[cfg(windows)]
            tool2phone_enabled: false,
        }
    }
}

pub(crate) fn settings_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(crate::session::current().data_dir.join("sharing.json"))
    }
    #[cfg(not(windows))]
    {
        let root = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|path| PathBuf::from(path).join(".config")));
        root.map(|path| path.join("Snip2Phone/sharing.json"))
    }
}

impl Settings {
    pub fn load() -> Result<Self, String> {
        let path = settings_path().ok_or("The settings directory is unavailable")?;
        Self::load_from(&path)
    }
    fn load_from(path: &Path) -> Result<Self, String> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.to_string()),
        };
        let mut settings: Self =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        settings.timeout_minutes = settings.timeout_minutes.clamp(1, 1440);
        settings.share_idle_minutes = settings.share_idle_minutes.clamp(1, 1440);
        if let Some(link) = &settings.folder_link {
            validate_link(link)?;
        }
        Ok(settings)
    }
    pub fn save(&self) -> Result<(), String> {
        let path = settings_path().ok_or("The settings directory is unavailable")?;
        self.save_to(&path)
    }
    fn save_to(&self, path: &Path) -> Result<(), String> {
        let parent = path
            .parent()
            .ok_or("The settings directory is unavailable")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
        file.write_all(&bytes).map_err(|error| error.to_string())?;
        file.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        file.persist(path).map_err(|error| error.to_string())?;
        Ok(())
    }
}

pub(crate) fn validate_link(text: &str) -> Result<String, String> {
    let link = text.trim();
    let parsed = url::Url::parse(link).map_err(|_| "Copy a provider's HTTPS sharing link first")?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Use an HTTPS sharing link from your cloud provider".into());
    }
    if link.len() > 2000 {
        return Err(
            "This link is too long for a readable QR. Use the provider's Copy link action.".into(),
        );
    }
    Ok(parsed.to_string())
}

struct SavedCopy {
    path: PathBuf,
    opened: Option<Instant>,
    delete_on_close: bool,
    expires: Option<Instant>,
    error_reported: bool,
}

#[derive(Default)]
pub(crate) struct SavedCopies(Mutex<Vec<SavedCopy>>);

impl SavedCopies {
    pub fn save(&self, bytes: &[u8], settings: &Settings) -> Result<PathBuf, String> {
        let folder = settings
            .folder
            .as_ref()
            .ok_or("Choose a synced folder first")?;
        if !folder.is_dir() {
            return Err(
                "The selected sync folder is unavailable. Reconnect it or choose another folder."
                    .into(),
            );
        }
        let mut file = tempfile::Builder::new()
            .prefix("Snip2Phone-")
            .suffix(".png")
            .tempfile_in(folder)
            .map_err(|error| error.to_string())?;
        file.write_all(bytes).map_err(|error| error.to_string())?;
        file.as_file()
            .sync_all()
            .map_err(|error| error.to_string())?;
        let (_file, path) = file.keep().map_err(|error| error.to_string())?;
        self.0.lock().unwrap().push(SavedCopy {
            path: path.clone(),
            opened: None,
            delete_on_close: settings.delete_on_close,
            expires: None,
            error_reported: false,
        });
        Ok(path)
    }

    pub fn mark_opened(&self, path: &Path, settings: &Settings) {
        if let Some(copy) = self
            .0
            .lock()
            .unwrap()
            .iter_mut()
            .find(|copy| copy.path == path)
            && copy.opened.is_none()
        {
            let opened = Instant::now();
            copy.opened = Some(opened);
            copy.expires = deadline(opened, settings);
        }
    }

    pub fn update_policy(&self, settings: &Settings) {
        for copy in self.0.lock().unwrap().iter_mut() {
            copy.delete_on_close = settings.delete_on_close;
            copy.expires = copy.opened.and_then(|opened| deadline(opened, settings));
        }
    }

    pub fn cleanup(&self, closing: bool) -> Vec<(PathBuf, Result<(), String>)> {
        let mut events = Vec::new();
        self.0.lock().unwrap().retain_mut(|copy| {
            // A configured policy never deletes an image before it has been opened.
            if copy.opened.is_none() {
                return true;
            }
            let expired = copy
                .expires
                .is_some_and(|deadline| Instant::now() >= deadline);
            if !expired && !(closing && copy.delete_on_close) {
                return true;
            }
            match std::fs::remove_file(&copy.path) {
                Ok(()) => {
                    events.push((copy.path.clone(), Ok(())));
                    false
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    events.push((copy.path.clone(), Ok(())));
                    false
                }
                Err(error) => {
                    if !copy.error_reported {
                        events.push((copy.path.clone(), Err(error.to_string())));
                        copy.error_reported = true;
                    }
                    true
                }
            }
        });
        events
    }
}

fn deadline(created: Instant, settings: &Settings) -> Option<Instant> {
    settings
        .delete_after_timeout
        .then(|| created + Duration::from_secs(settings.timeout_minutes.clamp(1, 1440) * 60))
}

pub(crate) fn filename(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Screenshot".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_timeout_migrates_old_settings_and_round_trips_with_bounds() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        std::fs::write(&path, br#"{"timeout_minutes":15}"#).unwrap();
        let mut settings = Settings::load_from(&path).unwrap();
        assert!(settings.stop_sharing_when_idle);
        assert_eq!(settings.share_idle_minutes, 5);
        settings.stop_sharing_when_idle = false;
        settings.share_idle_minutes = 60;
        settings.save_to(&path).unwrap();
        let loaded = Settings::load_from(&path).unwrap();
        assert!(!loaded.stop_sharing_when_idle);
        assert_eq!(loaded.share_idle_minutes, 60);
        settings.share_idle_minutes = 0;
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap().share_idle_minutes, 1);
        settings.share_idle_minutes = u64::MAX;
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap().share_idle_minutes, 1440);
    }
    #[cfg(windows)]
    #[test]
    fn remembers_the_last_mode_when_existing_settings_are_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sharing.json");
        std::fs::write(&path, br#"{"timeout_minutes":5}"#).unwrap();
        let mut settings = Settings::load_from(&path).unwrap();
        assert!(!settings.tool2phone_enabled);
        settings.receive_snip_folder = Some(folder.path().join("downloads"));
        settings.receive_tool_folder = Some(folder.path().join("screenshots"));
        for tool_mode in [true, false, true] {
            settings.tool2phone_enabled = tool_mode;
            settings.save_to(&path).unwrap();
            settings = Settings::load_from(&path).unwrap();
            assert_eq!(settings.tool2phone_enabled, tool_mode);
            assert_eq!(settings.timeout_minutes, 5);
            assert_eq!(
                settings.receive_snip_folder,
                Some(folder.path().join("downloads"))
            );
            assert_eq!(
                settings.receive_tool_folder,
                Some(folder.path().join("screenshots"))
            );
        }
    }
    #[test]
    fn cleanup_only_deletes_copies_created_by_the_app() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("original.png");
        std::fs::write(&original, b"original").unwrap();
        let copies = SavedCopies::default();
        let settings = Settings {
            folder: Some(directory.path().into()),
            delete_on_close: true,
            ..Default::default()
        };
        let saved = copies.save(b"capture", &settings).unwrap();
        assert_eq!(std::fs::read(&saved).unwrap(), b"capture");
        assert!(copies.cleanup(false).is_empty());
        assert!(copies.cleanup(true).is_empty());
        assert!(saved.exists());
        copies.mark_opened(&saved, &settings);
        assert_eq!(copies.cleanup(true).len(), 1);
        assert!(!saved.exists());
        assert!(original.exists());
    }
    #[test]
    fn expired_copies_are_removed_and_disabled_cleanup_preserves_files() {
        let directory = tempfile::tempdir().unwrap();
        let copies = SavedCopies::default();
        let settings = Settings {
            folder: Some(directory.path().into()),
            delete_on_close: false,
            delete_after_timeout: false,
            ..Default::default()
        };
        let path = copies.save(b"capture", &settings).unwrap();
        assert!(copies.cleanup(true).is_empty());
        assert!(path.exists());
        copies.mark_opened(&path, &settings);
        assert!(copies.cleanup(true).is_empty());
        copies.0.lock().unwrap()[0].expires = Some(Instant::now());
        assert_eq!(copies.cleanup(false).len(), 1);
        assert!(!path.exists());
    }
    #[test]
    fn defaults_enable_cleanup_and_missing_fields_use_those_defaults() {
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(settings.delete_on_close);
        assert!(settings.delete_after_timeout);
        assert_eq!(settings.timeout_minutes, 15);
    }

    #[test]
    fn policy_changes_and_expired_deadlines_wait_for_open_confirmation() {
        let directory = tempfile::tempdir().unwrap();
        let copies = SavedCopies::default();
        let settings = Settings {
            folder: Some(directory.path().into()),
            ..Default::default()
        };
        let path = copies.save(b"capture", &settings).unwrap();
        copies.0.lock().unwrap()[0].expires = Some(Instant::now());
        assert!(copies.cleanup(false).is_empty());
        assert!(copies.cleanup(true).is_empty());
        copies.update_policy(&settings);
        assert!(copies.0.lock().unwrap()[0].expires.is_none());
        copies.mark_opened(&path, &settings);
        let first = copies.0.lock().unwrap()[0].opened;
        copies.mark_opened(&path, &settings);
        assert_eq!(copies.0.lock().unwrap()[0].opened, first);
        assert!(copies.0.lock().unwrap()[0].expires.unwrap() > Instant::now());
        assert_eq!(copies.cleanup(true).len(), 1);
    }

    #[test]
    fn sharing_links_are_real_web_urls() {
        assert!(validate_link("file:///C:/capture.png").is_err());
        assert!(validate_link("C:/OneDrive/capture.png").is_err());
        assert!(validate_link("http://localhost/file").is_err());
        for link in [
            "https://1drv.ms/f/example",
            "https://drive.google.com/drive/folders/example",
            "https://www.icloud.com/iclouddrive/example",
        ] {
            assert_eq!(validate_link(link).unwrap(), link);
        }
    }
}
