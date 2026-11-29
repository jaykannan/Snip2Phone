//! Keep development/portable processes independent of the installed Windows app.
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

pub(crate) const INSTALL_KEY: &str = r"Software\Snip2Phone\Installer";
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Development,
    Installed,
    Portable,
}
#[derive(Clone)]
pub(crate) struct InstalledRelease {
    pub executable: PathBuf,
    pub version: Option<String>,
}
pub(crate) struct Session {
    pub kind: Kind,
    pub label: &'static str,
    pub data_dir: PathBuf,
    pub tray_class: String,
    pub hostname: String,
    pub startup_allowed: bool,
    pub hotkey_enabled: bool,
    pub notice: String,
}
fn normalized(path: &Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_lowercase()
}
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    matches!((std::fs::canonicalize(a),std::fs::canonicalize(b)),(Ok(a),Ok(b)) if a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()))
}
pub(crate) fn release_data_dir() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(|path| PathBuf::from(path).join("Snip2Phone"))
        .ok_or_else(|| "LOCALAPPDATA is unavailable".into())
}
fn file_version(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        Win32::Storage::FileSystem::*,
        core::{PCWSTR, w},
    };
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
        if size == 0 || size > 1024 * 1024 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
        let mut pointer = std::ptr::null_mut();
        let mut length = 0;
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut pointer, &mut length).as_bool()
            || pointer.is_null()
            || length < size_of::<VS_FIXEDFILEINFO>() as u32
        {
            return None;
        }
        let info = std::ptr::read_unaligned(pointer.cast::<VS_FIXEDFILEINFO>());
        if info.dwSignature != 0xfeef04bd {
            return None;
        }
        Some(format!(
            "{}.{}.{}",
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xffff,
            info.dwFileVersionLS >> 16
        ))
    }
}
pub(crate) fn installed_release() -> Result<Option<InstalledRelease>, String> {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = match root.open_subkey(INSTALL_KEY) {
        Ok(key) => key,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let folder: String = key.get_value("InstallDir").map_err(|e| e.to_string())?;
    let executable = PathBuf::from(folder).join("snip2phone.exe");
    if !executable.is_absolute() {
        return Err("Registered install location is not absolute".into());
    }
    if !executable.is_file() {
        return Ok(None);
    }
    Ok(Some(InstalledRelease {
        version: file_version(&executable),
        executable,
    }))
}
impl Session {
    fn build(
        executable: &Path,
        base: &Path,
        installed: Option<&InstalledRelease>,
        development: bool,
        enable_hotkey: bool,
    ) -> Self {
        let identity = format!("{:x}", Sha256::digest(normalized(executable).as_bytes()));
        let identity = &identity[..16];
        let kind = if development {
            Kind::Development
        } else if installed.is_some_and(|item| same_path(&item.executable, executable)) {
            Kind::Installed
        } else {
            Kind::Portable
        };
        let (label, data_dir, tray_class, hostname) = match kind {
            Kind::Installed => (
                "Snip2Phone",
                base.to_path_buf(),
                "Snip2PhoneTrayWindow".into(),
                "snip2phone.local.".into(),
            ),
            Kind::Development => (
                "Snip2Phone Dev",
                base.join("Development").join(identity),
                format!("Snip2PhoneDevelopmentTray-{identity}"),
                format!("snip2phone-dev-{identity}.local."),
            ),
            Kind::Portable => (
                "Snip2Phone Portable",
                base.join("Portable").join(identity),
                format!("Snip2PhonePortableTray-{identity}"),
                format!("snip2phone-portable-{identity}.local."),
            ),
        };
        let hotkey_enabled = enable_hotkey
            || kind == Kind::Development
            || kind == Kind::Installed
            || (kind == Kind::Portable && installed.is_none());
        let startup_allowed =
            kind != Kind::Development && (kind == Kind::Installed || installed.is_none());
        let description = match kind {
            Kind::Installed => "Installed release session.",
            Kind::Development => {
                "Development session: separate settings, tray and LAN endpoint. Default shortcut: Ctrl+Shift+Print Screen. Startup and online updates are disabled."
            }
            Kind::Portable => {
                "Portable session: settings and updates belong only to this executable location."
            }
        };
        let mut notice = description.to_string();
        if let Some(installed) = installed
            && kind != Kind::Installed
        {
            notice.push_str(&format!(
                " Installed release {} detected; its files and preferences are left alone.",
                installed
                    .version
                    .as_deref()
                    .map(|v| format!("v{v}"))
                    .unwrap_or_else(|| "(version unavailable)".into())
            ));
        }
        if !hotkey_enabled {
            notice.push_str(" Global shortcut is off in this session; use Capture or opt in with --enable-session-hotkey.");
        }
        Self {
            kind,
            label,
            data_dir,
            tray_class,
            hostname,
            startup_allowed,
            hotkey_enabled,
            notice,
        }
    }
    pub fn server_port(&self) -> u16 {
        if self.kind == Kind::Installed {
            8080
        } else {
            0
        }
    }
}
pub(crate) fn current() -> &'static Session {
    static SESSION: OnceLock<Session> = OnceLock::new();
    SESSION.get_or_init(|| {
        let executable =
            std::env::current_exe().unwrap_or_else(|_| PathBuf::from("snip2phone.exe"));
        let base = release_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("Snip2Phone"));
        let installed = installed_release();
        let mut session = Session::build(
            &executable,
            &base,
            installed.as_ref().ok().and_then(Option::as_ref),
            cfg!(debug_assertions),
            std::env::args().any(|arg| arg == "--enable-session-hotkey"),
        );
        if let Err(error) = installed {
            // Development keeps its separate shortcut; other local copies defer to the release.
            session.startup_allowed = false;
            session.hotkey_enabled = session.kind == Kind::Development;
            session
                .notice
                .push_str(&format!(" Could not inspect release installation: {error}"));
        }
        session
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installed_debug_and_portable_sessions_have_distinct_ownership() {
        let directory = tempfile::tempdir().unwrap();
        let installed_exe = directory.path().join("installed.exe");
        std::fs::write(&installed_exe, b"release").unwrap();
        let local_exe = directory.path().join("local.exe");
        std::fs::write(&local_exe, b"dev").unwrap();
        let installed = InstalledRelease {
            executable: installed_exe.clone(),
            version: Some("0.2.0".into()),
        };
        let release = Session::build(
            &installed_exe,
            directory.path(),
            Some(&installed),
            false,
            false,
        );
        let debug = Session::build(&local_exe, directory.path(), Some(&installed), true, false);
        let portable = Session::build(&local_exe, directory.path(), Some(&installed), false, false);
        assert_eq!(release.kind, Kind::Installed);
        assert_eq!(release.data_dir, directory.path());
        assert_eq!(release.server_port(), 8080);
        assert!(release.startup_allowed && release.hotkey_enabled);
        for local in [&debug, &portable] {
            assert_ne!(local.data_dir, release.data_dir);
            assert_ne!(local.tray_class, release.tray_class);
            assert_ne!(local.hostname, release.hostname);
            assert_eq!(local.server_port(), 0);
            assert!(!local.startup_allowed);
            assert_eq!(local.hotkey_enabled, local.kind == Kind::Development);
            assert!(local.notice.contains("v0.2.0 detected"));
        }
        assert_ne!(debug.data_dir, portable.data_dir);
        let opt_in = Session::build(&local_exe, directory.path(), Some(&installed), false, true);
        assert!(opt_in.hotkey_enabled);
        assert!(!opt_in.startup_allowed);
    }
    #[test]
    fn separate_checkouts_and_portable_copies_do_not_share_settings_or_instances() {
        let directory = tempfile::tempdir().unwrap();
        let first = directory.path().join("one.exe");
        std::fs::write(&first, b"a").unwrap();
        let second = directory.path().join("two.exe");
        std::fs::write(&second, b"b").unwrap();
        for development in [true, false] {
            let a = Session::build(&first, directory.path(), None, development, false);
            let b = Session::build(&second, directory.path(), None, development, false);
            assert_ne!(a.data_dir, b.data_dir);
            assert_ne!(a.tray_class, b.tray_class);
            assert_ne!(a.hostname, b.hostname);
            let again = Session::build(&first, directory.path(), None, development, false);
            assert_eq!(a.data_dir, again.data_dir);
            assert_eq!(a.tray_class, again.tray_class);
        }
    }
}
