//! Background GitHub release checks. MSI installs stay managed by Windows Installer;
//! portable copies use self-replace only after sharing/UI have shut down.
use crate::ui::State;
use reqwest::blocking::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

pub(crate) const ENABLED: bool = !cfg!(debug_assertions);
const DEBUG_MESSAGE: &str = "Development build: online updates are disabled.";
pub(crate) const RELEASES: &str = "https://github.com/jaykannan/Snip2Phone/releases";
const API: &str = "https://api.github.com/repos/jaykannan/Snip2Phone/releases/latest";
const MAX_DOWNLOAD: u64 = 256 * 1024 * 1024;
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const INSTALL_KEY: &str = r"Software\Snip2Phone\Installer";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Kind {
    Portable,
    Msi,
}
impl Kind {
    fn extension(self) -> &'static str {
        match self {
            Self::Portable => "exe",
            Self::Msi => "msi",
        }
    }
}

#[derive(Clone, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct ReleaseNotes {
    pub version: String,
    pub title: String,
    pub body: String,
}
impl ReleaseNotes {
    fn new(version: String, title: Option<String>, body: Option<String>) -> Self {
        let title = title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("What’s new in v{version}"));
        let body=body.filter(|body|!body.trim().is_empty()).unwrap_or_else(||"No release notes were provided for this version. You can open its GitHub release page below.".into());
        let mut limited: String = body.chars().take(32_768).collect();
        if limited.len() < body.len() {
            limited.push_str("\n\nOpen GitHub for the complete release notes.");
        }
        Self {
            version,
            title: title.chars().take(160).collect(),
            body: limited,
        }
    }
    pub fn url(&self) -> String {
        format!("{RELEASES}/tag/v{}", self.version)
    }
}

#[derive(Clone)]
pub(crate) struct Available {
    pub version: String,
    notes: ReleaseNotes,
    asset: Asset,
    kind: Kind,
}
#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    version: String,
    #[serde(default)]
    notes: Option<ReleaseNotes>,
    payload: PathBuf,
    target: PathBuf,
    sha256: String,
    size: u64,
    kind: Kind,
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    automatic: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { automatic: true }
    }
}

pub(crate) struct View {
    pub automatic: bool,
    pub working: bool,
    pub message: String,
    pub available: Option<Available>,
    pub notes: Option<ReleaseNotes>,
    pub notes_open: bool,
    pending: Option<Pending>,
}
impl Default for View {
    fn default() -> Self {
        Self {
            automatic: true,
            working: false,
            message: "Checks GitHub for stable releases; verified updates apply when you quit."
                .into(),
            available: None,
            notes: None,
            notes_open: false,
            pending: None,
        }
    }
}
impl View {
    pub fn ready(&self) -> bool {
        self.pending.is_some()
    }
}

fn root() -> Result<PathBuf, String> {
    // MSI helpers run from a temporary copy, but must use the installed release's cache.
    let installed_cache = crate::session::release_data_dir()?.join("updates");
    if std::env::args().nth(1).as_deref() == Some("--apply-msi-update")
        && std::env::current_exe()
            .ok()
            .is_some_and(|exe| is_helper(&exe, &installed_cache))
    {
        return Ok(installed_cache);
    }
    Ok(crate::session::current().data_dir.join("updates"))
}

fn store<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid update settings path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(&mut file, value).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
fn same_path(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => false,
    }
}
fn installed_target(executable: &Path) -> bool {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(INSTALL_KEY)
        .and_then(|key| key.get_value::<String, _>("InstallDir"))
        .is_ok_and(|path| same_path(&PathBuf::from(path).join("snip2phone.exe"), executable))
}
fn stable_version(tag: &str) -> Result<Version, String> {
    let version = Version::parse(
        tag.strip_prefix('v')
            .ok_or("Release tags must be vMAJOR.MINOR.PATCH")?,
    )
    .map_err(|e| e.to_string())?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version.major > 255
        || version.minor > 255
        || version.patch > 65535
    {
        return Err(
            "Release version must be stable and fit Windows Installer version limits".into(),
        );
    }
    Ok(version)
}
fn asset_name(version: &str, kind: Kind) -> String {
    format!("Snip2Phone-{version}-windows-x86_64.{}", kind.extension())
}
fn digest(asset: &Asset) -> Result<String, String> {
    let hash = asset
        .digest
        .as_deref()
        .and_then(|value| value.strip_prefix("sha256:"))
        .ok_or("GitHub has not supplied the asset's SHA-256 digest; update was not downloaded")?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid release SHA-256 digest".into());
    }
    Ok(hash.to_ascii_lowercase())
}
fn select(release: Release, current: &Version, kind: Kind) -> Result<Option<Available>, String> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let version = stable_version(&release.tag_name)?;
    if version <= *current {
        return Ok(None);
    }
    let name = asset_name(&version.to_string(), kind);
    let asset = release
        .assets
        .into_iter()
        .find(|asset| asset.name == name)
        .ok_or_else(|| {
            format!(
                "Release {} has no Windows {} asset yet",
                version,
                kind.extension()
            )
        })?;
    if asset.size == 0 || asset.size > MAX_DOWNLOAD {
        return Err("Release asset has an invalid size".into());
    }
    let expected = format!("{RELEASES}/download/{}/{name}", release.tag_name);
    if !asset.browser_download_url.eq_ignore_ascii_case(&expected) {
        return Err("Release asset is not from this repository's HTTPS release URL".into());
    }
    digest(&asset)?;
    Ok(Some(Available {
        version: version.to_string(),
        notes: ReleaseNotes::new(version.to_string(), release.name, release.body),
        asset,
        kind,
    }))
}
fn client() -> Result<Client, String> {
    if !ENABLED {
        return Err(DEBUG_MESSAGE.into());
    }
    Client::builder()
        .user_agent(concat!("Snip2Phone/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.url().scheme() != "https" {
                attempt.error("HTTPS is required for updates")
            } else if attempt.previous().len() >= 5 {
                attempt.error("Too many update redirects")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|e| e.to_string())
}
fn latest(client: &Client) -> Result<Option<Available>, String> {
    if !cfg!(target_arch = "x86_64") {
        return Err("Automatic updates currently support Windows x86_64 only".into());
    }
    let response = client
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .map_err(|e| e.to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    response
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("Release metadata exceeds the size limit".into());
    }
    let release = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    select(
        release,
        &Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?,
        if installed_target(&executable) {
            Kind::Msi
        } else {
            Kind::Portable
        },
    )
}
fn copy_verified(
    mut input: impl Read,
    output: &mut impl Write,
    expected_size: u64,
    expected_hash: &str,
    mut progress: impl FnMut(u64) -> Result<(), String>,
) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut total = 0;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let length = input.read(&mut buffer).map_err(|e| e.to_string())?;
        if length == 0 {
            break;
        }
        total += length as u64;
        if total > expected_size || total > MAX_DOWNLOAD {
            return Err("Update download exceeded its declared size".into());
        }
        output
            .write_all(&buffer[..length])
            .map_err(|e| e.to_string())?;
        hash.update(&buffer[..length]);
        progress(total)?;
    }
    if total != expected_size {
        return Err("Update download was incomplete".into());
    }
    if format!("{:x}", hash.finalize()) != expected_hash {
        return Err("Update checksum mismatch; existing app was not changed".into());
    }
    Ok(())
}
fn verify(pending: &Pending) -> Result<(), String> {
    let file = fs::File::open(&pending.payload).map_err(|e| e.to_string())?;
    copy_verified(
        file,
        &mut std::io::sink(),
        pending.size,
        &pending.sha256,
        |_| Ok(()),
    )
}
fn validate_pending(pending: &Pending, cache: &Path) -> Result<(), String> {
    let version = stable_version(&format!("v{}", pending.version))?;
    if version <= Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())? {
        return Err("Staged update is not newer than this app".into());
    }
    let expected = cache.join(asset_name(&pending.version, pending.kind));
    if !same_path(&pending.payload, &expected)
        || pending.size == 0
        || pending.size > MAX_DOWNLOAD
        || pending.sha256.len() != 64
        || !pending.sha256.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid staged update metadata".into());
    }
    verify(pending)
}
fn download(client: &Client, available: &Available, state: &State) -> Result<Pending, String> {
    let cache = root()?;
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(&cache).map_err(|e| e.to_string())?;
    let response = client
        .get(&available.asset.browser_download_url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let sha256 = digest(&available.asset)?;
    let mut last = 0;
    copy_verified(
        response,
        &mut file,
        available.asset.size,
        &sha256,
        |total| {
            if state.closed.load(Ordering::Relaxed) {
                return Err("Download paused because the app is quitting".into());
            }
            if total - last >= 1024 * 1024 || total == available.asset.size {
                last = total;
                state.view.lock().unwrap().updates.message = format!(
                    "Downloading v{}: {}%",
                    available.version,
                    total * 100 / available.asset.size
                );
            }
            Ok(())
        },
    )?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    let payload = cache.join(&available.asset.name);
    file.persist(&payload).map_err(|e| e.to_string())?;
    let pending = Pending {
        version: available.version.clone(),
        notes: Some(available.notes.clone()),
        payload,
        target: std::env::current_exe().map_err(|e| e.to_string())?,
        sha256,
        size: available.asset.size,
        kind: available.kind,
    };
    store(&cache.join("pending.json"), &pending)?;
    Ok(pending)
}
fn finish(state: &State, result: Result<(), String>) {
    if let Err(error) = result {
        let message = format!("Update check/download failed: {error}");
        state.view.lock().unwrap().updates.message = message.clone();
        state.log(message);
    }
    state.view.lock().unwrap().updates.working = false;
}
fn check_and_download(state: &State, explicit_download: bool) -> Result<(), String> {
    state.view.lock().unwrap().updates.working = true;
    let client = client()?;
    let available = if explicit_download {
        state.view.lock().unwrap().updates.available.clone()
    } else {
        state.view.lock().unwrap().updates.message = "Checking GitHub releases…".into();
        latest(&client)?
    };
    let Some(available) = available else {
        let mut view = state.view.lock().unwrap();
        if let Some(pending) = &view.updates.pending {
            view.updates.message = format!(
                "Version {} is verified and ready to install.",
                pending.version
            );
        } else {
            view.updates.message = "No newer stable Windows release is available.".into();
            view.updates.available = None;
        }
        return Ok(());
    };
    let should_download = {
        let mut view = state.view.lock().unwrap();
        view.updates.notes = Some(available.notes.clone());
        if view
            .updates
            .pending
            .as_ref()
            .is_some_and(|pending| pending.version == available.version)
        {
            view.updates.message = format!(
                "Version {} is verified and ready to install.",
                available.version
            );
            return Ok(());
        }
        view.updates.message = format!("Version {} is available.", available.version);
        view.updates.available = Some(available.clone());
        explicit_download || view.updates.automatic
    };
    if should_download {
        let pending = download(&client, &available, state)?;
        {
            let mut view = state.view.lock().unwrap();
            view.updates.pending = Some(pending);
            view.updates.message = if view.updates.automatic {
                format!(
                    "Version {} is ready. Applies when you quit, or choose Install and restart after sharing.",
                    available.version
                )
            } else {
                format!(
                    "Version {} is ready. Choose Install and restart after sharing; automatic installation is off.",
                    available.version
                )
            };
        }
        state.log(format!(
            "Verified Windows update v{} is staged; the running app is unchanged.",
            available.version
        ));
    }
    Ok(())
}

pub(crate) fn initialize() -> View {
    if !ENABLED {
        return View {
            automatic: false,
            message: DEBUG_MESSAGE.into(),
            ..View::default()
        };
    }
    let mut view = View::default();
    let Ok(cache) = root() else {
        view.automatic = false;
        view.message = "Update settings directory unavailable.".into();
        return view;
    };
    match fs::read(cache.join("settings.json")) {
        Ok(bytes) => match serde_json::from_slice::<Settings>(&bytes) {
            Ok(settings) => view.automatic = settings.automatic,
            Err(error) => {
                view.automatic = false;
                view.message = format!("Could not read update preferences: {error}");
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            view.automatic = false;
            view.message = format!("Could not read update preferences: {error}");
        }
    }
    if let Ok(bytes) = fs::read(cache.join("pending.json")) {
        let restored = serde_json::from_slice::<Pending>(&bytes)
            .map_err(|e| e.to_string())
            .and_then(|pending| {
                validate_pending(&pending, &cache)?;
                if !same_path(
                    &pending.target,
                    &std::env::current_exe().map_err(|e| e.to_string())?,
                ) {
                    return Err("Update belongs to a different app location".into());
                }
                Ok(pending)
            });
        if let Ok(pending) = restored {
            view.notes = Some(
                pending
                    .notes
                    .clone()
                    .filter(|notes| notes.version == pending.version)
                    .unwrap_or_else(|| ReleaseNotes::new(pending.version.clone(), None, None)),
            );
            view.message = format!("Verified version {} is ready to install.", pending.version);
            view.pending = Some(pending);
        }
    }
    if let Ok(error) = fs::read_to_string(cache.join("last-error.txt")) {
        view.message = error;
    }
    view
}
pub(crate) fn start(state: Arc<State>) {
    if !ENABLED {
        return;
    }
    std::thread::spawn(move || {
        let mut due = Instant::now() + Duration::from_secs(5);
        while !state.closed.load(Ordering::Relaxed) {
            let requested = state.update_check.swap(false, Ordering::Relaxed);
            let download = state.update_download.swap(false, Ordering::Relaxed);
            let automatic = state.view.lock().unwrap().updates.automatic;
            if requested || download || (automatic && Instant::now() >= due) {
                finish(&state, check_and_download(&state, download));
                due = Instant::now() + CHECK_INTERVAL;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
pub(crate) fn set_automatic(state: &State, automatic: bool) {
    if !ENABLED {
        return;
    }
    let result =
        root().and_then(|cache| store(&cache.join("settings.json"), &Settings { automatic }));
    match result {
        Ok(()) => {
            {
                let mut view = state.view.lock().unwrap();
                view.updates.automatic = automatic;
                view.updates.message = if automatic {
                    "Automatic update checks and download are on; ready updates apply on Quit."
                        .into()
                } else {
                    "Automatic updates are off. Manual Check, Download and Install remain available.".into()
                };
            }
            if automatic {
                state.update_check.store(true, Ordering::Relaxed);
            }
        }
        Err(error) => {
            state.view.lock().unwrap().updates.message =
                format!("Could not save update preference: {error}")
        }
    }
}
pub(crate) fn request_install(state: &State) {
    if !ENABLED {
        return;
    }
    let view = state.view.lock().unwrap();
    if !view.busy && !view.recording_hotkey && !view.updates.working && view.updates.ready() {
        state.update_restart.store(true, Ordering::Relaxed);
        state.closed.store(true, Ordering::Relaxed);
    }
}
fn remember_error(error: &str) {
    if let Ok(cache) = root() {
        let _ = fs::create_dir_all(&cache);
        let _ = fs::write(cache.join("last-error.txt"), error);
    }
}
fn launch(executable: &Path) -> Result<(), String> {
    Command::new(executable)
        .arg("--show")
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn apply(pending: &Pending, restart: bool) -> Result<(), String> {
    let cache = root()?;
    validate_pending(pending, &cache)?;
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    if !same_path(&pending.target, &executable) {
        return Err("Staged update targets another executable".into());
    }
    if pending.kind == Kind::Portable {
        self_replace::self_replace(&pending.payload).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(cache.join("pending.json"));
        let _ = fs::remove_file(&pending.payload);
        let _ = fs::remove_file(cache.join("last-error.txt"));
        if restart {
            launch(&executable)?;
        }
    } else {
        if !installed_target(&executable) {
            return Err(
                "MSI installation registration is missing; reinstall the MSI manually".into(),
            );
        }
        let helper = cache.join(format!("apply-helper-{}.exe", std::process::id()));
        fs::copy(&executable, &helper).map_err(|e| e.to_string())?;
        Command::new(&helper)
            .arg("--apply-msi-update")
            .arg(cache.join("pending.json"))
            .arg(std::process::id().to_string())
            .arg(if restart { "restart" } else { "quit" })
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
pub(crate) fn on_exit(state: &State) {
    if !ENABLED {
        return;
    }
    let restart = state.update_restart.load(Ordering::Relaxed);
    let pending = {
        let view = state.view.lock().unwrap();
        if !view.updates.working && (view.updates.automatic || restart) {
            view.updates.pending.clone()
        } else {
            None
        }
    };
    if let Some(pending) = pending
        && let Err(error) = apply(&pending, restart)
    {
        remember_error(&format!(
            "Could not finish the update: {error}. Reopen the app to check its installed version."
        ));
        if restart {
            let _ = launch(&pending.target);
        }
    }
}
fn run_msi_helper(manifest: &Path, parent: u32, restart: bool) -> Result<(), String> {
    use windows::Win32::{Foundation::*, System::Threading::*};
    let cache = root()?;
    if !same_path(manifest, &cache.join("pending.json")) {
        return Err("Invalid update manifest location".into());
    }
    let pending: Pending = serde_json::from_slice(&fs::read(manifest).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if pending.kind != Kind::Msi || !installed_target(&pending.target) {
        return Err("Invalid installed update target".into());
    }
    validate_pending(&pending, &cache)?;
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, parent) {
            Ok(handle) => {
                let result = WaitForSingleObject(handle, 30_000);
                let _ = CloseHandle(handle);
                if result != WAIT_OBJECT_0 {
                    return Err("The previous app has not exited; update was not installed".into());
                }
            }
            Err(error)
                if error.code()
                    == windows::core::HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or("Windows system directory unavailable")?;
    let status = Command::new(system.join("System32/msiexec.exe"))
        .arg("/i")
        .arg(&pending.payload)
        .args(["/passive", "/norestart", "/L*v"])
        .arg(cache.join("installer.log"))
        .creation_flags(0x08000000)
        .status()
        .map_err(|e| e.to_string())?;
    if !matches!(status.code(), Some(0 | 3010)) {
        return Err(format!(
            "Windows Installer returned {:?}; see installer.log",
            status.code()
        ));
    }
    let _ = fs::remove_file(manifest);
    let _ = fs::remove_file(&pending.payload);
    let _ = fs::remove_file(cache.join("last-error.txt"));
    if restart {
        launch(&pending.target)?;
    }
    Ok(())
}
fn is_helper(executable: &Path, cache: &Path) -> bool {
    executable
        .parent()
        .is_some_and(|parent| same_path(parent, cache))
        && executable
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.strip_prefix("apply-helper-")
                    .and_then(|name| name.strip_suffix(".exe"))
                    .is_some_and(|pid| pid.parse::<u32>().is_ok())
            })
}

/// Runs before normal startup so the copied helper never creates a GUI/tray icon.
pub(crate) fn handle_helper(args: &[String]) -> bool {
    if args.get(1).map(String::as_str) != Some("--apply-msi-update") {
        return false;
    }
    if !ENABLED {
        return true;
    }
    let helper_location = std::env::current_exe()
        .ok()
        .is_some_and(|path| root().ok().is_some_and(|cache| is_helper(&path, &cache)));
    if !helper_location {
        remember_error("MSI helper cannot run from the installed/portable executable.");
        return true;
    }
    let result = match (
        args.get(2),
        args.get(3).and_then(|value| value.parse::<u32>().ok()),
        args.get(4),
    ) {
        (Some(manifest), Some(parent), Some(mode)) if mode == "restart" || mode == "quit" => {
            run_msi_helper(Path::new(manifest), parent, mode == "restart")
        }
        _ => Err("Invalid MSI update-helper arguments".into()),
    };
    if let Err(error) = result {
        remember_error(&format!("Could not install update: {error}"));
    }
    let _ = self_replace::self_delete();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str) -> Release {
        let version = tag.trim_start_matches('v');
        let name = asset_name(version, Kind::Portable);
        Release {
            tag_name: tag.into(),
            name: Some("Screenshot improvements".into()),
            body: Some("## Improvements\n- Faster capture\n- Clearer QR codes".into()),
            draft: false,
            prerelease: false,
            assets: vec![Asset {
                name: name.clone(),
                browser_download_url: format!("{RELEASES}/download/{tag}/{name}"),
                size: 3,
                digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
            }],
        }
    }
    #[test]
    fn release_notes_follow_the_available_version_and_survive_staging() {
        let available = select(release("v1.1.0"), &Version::new(1, 0, 0), Kind::Portable)
            .unwrap()
            .unwrap();
        assert_eq!(available.notes.version, "1.1.0");
        assert_eq!(available.notes.title, "Screenshot improvements");
        assert!(available.notes.body.contains("Faster capture"));
        assert_eq!(available.notes.url(), format!("{RELEASES}/tag/v1.1.0"));
        let pending = Pending {
            version: available.version,
            notes: Some(available.notes),
            payload: "sample.exe".into(),
            target: "app.exe".into(),
            sha256: "0".repeat(64),
            size: 1,
            kind: Kind::Portable,
        };
        let restored: Pending =
            serde_json::from_slice(&serde_json::to_vec(&pending).unwrap()).unwrap();
        assert!(restored.notes.unwrap().body.contains("Clearer QR codes"));
    }

    #[test]
    fn absent_or_large_release_notes_have_a_safe_readable_fallback() {
        let notes = ReleaseNotes::new("1.1.0".into(), None, Some("   ".into()));
        assert!(notes.body.contains("No release notes"));
        assert!(notes.title.contains("v1.1.0"));
        let unicode = "😀".repeat(40_000);
        let notes = ReleaseNotes::new("1.1.0".into(), None, Some(unicode));
        assert!(notes.body.ends_with("complete release notes."));
        assert!(notes.body.chars().count() < 33_000);
        let old: Pending=serde_json::from_str(r#"{"version":"1.1.0","payload":"sample.exe","target":"app.exe","sha256":"0","size":1,"kind":"Portable"}"#).unwrap();
        assert!(old.notes.is_none());
    }

    #[test]
    fn stable_release_selection_never_downgrades_or_selects_previews() {
        let current = Version::new(1, 0, 0);
        assert!(
            select(release("v1.0.0"), &current, Kind::Portable)
                .unwrap()
                .is_none()
        );
        assert!(
            select(release("v0.9.0"), &current, Kind::Portable)
                .unwrap()
                .is_none()
        );
        let mut preview = release("v2.0.0");
        preview.prerelease = true;
        assert!(select(preview, &current, Kind::Portable).unwrap().is_none());
        assert_eq!(
            select(release("v1.1.0"), &current, Kind::Portable)
                .unwrap()
                .unwrap()
                .version,
            "1.1.0"
        );
        assert!(select(release("v1.1.0"), &current, Kind::Msi).is_err());
    }
    #[test]
    fn invalid_release_sources_digests_and_versions_are_rejected() {
        let current = Version::new(0, 0, 0);
        for url in ["http://github.com/x.exe", "https://evil.invalid/update.exe"] {
            let mut item = release("v1.0.0");
            item.assets[0].browser_download_url = url.into();
            assert!(select(item, &current, Kind::Portable).is_err());
        }
        let mut missing = release("v1.0.0");
        missing.assets[0].digest = None;
        assert!(select(missing, &current, Kind::Portable).is_err());
        for tag in [
            "v1.2.3-beta.1",
            "v1.2.3+build",
            "v256.0.0",
            "v1.1.65536",
            "1.2.3",
            "v1.2.3/../../bad",
        ] {
            assert!(stable_version(tag).is_err());
        }
    }
    #[test]
    fn corrupt_truncated_oversized_or_cancelled_downloads_never_pass_verification() {
        let hash = format!("{:x}", Sha256::digest(b"abc"));
        assert!(copy_verified(&b"abc"[..], &mut Vec::new(), 3, &hash, |_| Ok(())).is_ok());
        for (bytes, size) in [
            (b"ab".as_slice(), 3),
            (b"abcd".as_slice(), 3),
            (b"bad".as_slice(), 3),
        ] {
            assert!(copy_verified(bytes, &mut Vec::new(), size, &hash, |_| Ok(())).is_err());
        }
        assert!(
            copy_verified(&b"abc"[..], &mut Vec::new(), 3, &hash, |_| Err(
                "quit".into()
            ))
            .is_err()
        );
    }
    #[test]
    #[cfg(not(debug_assertions))]
    fn install_and_restart_waits_until_sharing_and_downloads_have_finished() {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.updates.pending = Some(Pending {
                version: "1.0.0".into(),
                notes: None,
                payload: "unused.exe".into(),
                target: "unused.exe".into(),
                sha256: "0".repeat(64),
                size: 1,
                kind: Kind::Portable,
            });
            view.busy = true;
        }
        request_install(&state);
        assert!(!state.closed.load(Ordering::Relaxed));
        {
            let mut view = state.view.lock().unwrap();
            view.busy = false;
            view.updates.working = true;
        }
        request_install(&state);
        assert!(!state.closed.load(Ordering::Relaxed));
        state.view.lock().unwrap().updates.working = false;
        request_install(&state);
        assert!(state.closed.load(Ordering::Relaxed));
        assert!(state.update_restart.load(Ordering::Relaxed));
    }

    #[test]
    #[cfg(debug_assertions)]
    fn debug_build_cannot_enable_network_checks_or_install_updates() {
        assert!(client().is_err());
        let state = State::new();
        assert!(!state.view.lock().unwrap().updates.automatic);
        assert!(
            state
                .view
                .lock()
                .unwrap()
                .updates
                .message
                .contains("Development build")
        );
        assert!(!state.view.lock().unwrap().updates.ready());
        set_automatic(&state, true);
        assert!(!state.view.lock().unwrap().updates.automatic);
        request_install(&state);
        assert!(!state.closed.load(Ordering::Relaxed));
        assert!(!state.update_restart.load(Ordering::Relaxed));
    }

    #[test]
    fn installed_executable_cannot_be_mistaken_for_a_disposable_helper() {
        let directory = tempfile::tempdir().unwrap();
        let cache = directory.path().join("updates");
        fs::create_dir(&cache).unwrap();
        let original = directory.path().join("snip2phone.exe");
        fs::write(&original, b"app").unwrap();
        assert!(!is_helper(&original, &cache));
        for (name, expected) in [
            ("snip2phone.exe", false),
            ("apply-helper-no.exe", false),
            ("apply-helper-42.exe", true),
        ] {
            let file = cache.join(name);
            fs::write(&file, b"app").unwrap();
            assert_eq!(is_helper(&file, &cache), expected);
        }
    }

    #[test]
    #[ignore = "requires the public GitHub release API"]
    fn live_github_release_feed() {
        let result = latest(&client().unwrap()).unwrap();
        println!(
            "Release API reachable; newer compatible asset: {}",
            result
                .map(|item| item.version)
                .unwrap_or_else(|| "none".into())
        );
    }

    #[test]
    fn staged_metadata_cannot_escape_cache_or_target_an_old_version() {
        let current = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let next = if current.patch < 65535 {
            Version::new(current.major, current.minor, current.patch + 1)
        } else if current.minor < 255 {
            Version::new(current.major, current.minor + 1, 0)
        } else if current.major < 255 {
            Version::new(current.major + 1, 0, 0)
        } else {
            return;
        };
        let version = next.to_string();
        let directory = tempfile::tempdir().unwrap();
        let payload = directory.path().join(asset_name(&version, Kind::Portable));
        fs::write(&payload, b"abc").unwrap();
        let mut pending = Pending {
            version,
            notes: None,
            payload: payload.clone(),
            target: payload,
            sha256: format!("{:x}", Sha256::digest(b"abc")),
            size: 3,
            kind: Kind::Portable,
        };
        validate_pending(&pending, directory.path()).unwrap();
        pending.payload = directory.path().join("other.exe");
        assert!(validate_pending(&pending, directory.path()).is_err());
        pending.version = "0.0.0".into();
        assert!(validate_pending(&pending, directory.path()).is_err());
    }
}
