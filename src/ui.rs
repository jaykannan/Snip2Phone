use qrcode::QrCode;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};
use std::{collections::VecDeque, time::Instant};
#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum CaptureMode {
    Screen,
    Rectangle,
    Window,
}
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CaptureVisibility {
    Visible,
    MinimizeRequested,
    Minimized,
    RestoreRequested,
}
pub(crate) struct View {
    #[cfg(windows)]
    pub updates: crate::updater::View,
    #[cfg(windows)]
    pub start_with_windows: bool,
    #[cfg(windows)]
    pub startup_message: String,
    #[cfg(windows)]
    pub hotkey: crate::hotkey::Hotkey,
    #[cfg(windows)]
    pub recording_hotkey: bool,
    #[cfg(windows)]
    pub hotkey_candidate: Option<crate::hotkey::Hotkey>,
    #[cfg(windows)]
    pub pending_hotkey: Option<crate::hotkey::Hotkey>,
    #[cfg(windows)]
    pub hotkey_message: String,
    #[cfg(windows)]
    pub tool2phone_active: bool,
    #[cfg(windows)]
    pub tool2phone_message: String,
    #[cfg(windows)]
    pub notification_message: String,
    #[cfg(windows)]
    pub tool2phone_shortcut_at: Option<Instant>,
    #[cfg(windows)]
    pub tool2phone_shortcut_count: u64,
    #[cfg(windows)]
    pub tool2phone_popup_until: Option<Instant>,
    pub receiving_only: bool,
    pub incoming_message: String,
    pub last_received: Option<std::path::PathBuf>,
    pub capture_mode: CaptureMode,
    pub all_screens: bool,
    pub capture_position: Option<(i32, i32)>,
    #[cfg(windows)]
    pub capture_visibility: CaptureVisibility,
    pub status: String,
    pub network: String,
    pub url: String,
    pub qr: Option<QrCode>,
    pub ip_qr: Option<QrCode>,
    pub use_ip_address: bool,
    pub can_use_cloud: bool,
    pub client_connected: bool,
    pub image_opened_at: Option<Instant>,
    pub share_last_activity: Option<std::time::SystemTime>,
    pub cloud_active: bool,
    pub cloud_settings: crate::cloud::Settings,
    pub cloud_message: String,
    pub saved_path: Option<std::path::PathBuf>,
    pub ip_url: String,
    pub logs: VecDeque<String>,
    pub log_revision: u64,
    pub busy: bool,
    pub finished: bool,
}
pub(crate) struct State {
    #[cfg(windows)]
    pub update_check: AtomicBool,
    #[cfg(windows)]
    pub update_download: AtomicBool,
    #[cfg(windows)]
    pub update_restart: AtomicBool,
    #[cfg(windows)]
    pub tray_available: AtomicBool,
    #[cfg(windows)]
    pub show_window: AtomicBool,
    #[cfg(windows)]
    pub tool2phone_image: Mutex<Option<Vec<u8>>>,
    #[cfg(windows)]
    pub tool2phone_enabled: AtomicBool,
    #[cfg(windows)]
    pub tool2phone_listening: AtomicBool,
    #[cfg(windows)]
    pub tool2phone_waiting: AtomicBool,
    #[cfg(windows)]
    pub tool2phone_generation: Arc<std::sync::atomic::AtomicU64>,
    pub view: Mutex<View>,
    started: Instant,
    pub stop: AtomicBool,
    pub closed: AtomicBool,
    pub cloud_requested: AtomicBool,
    pub receive_requested: AtomicBool,
    pub incoming_uploads: Arc<tokio::sync::Semaphore>,
    pub saved_copies: crate::cloud::SavedCopies,
}
impl State {
    pub fn new() -> Arc<Self> {
        #[cfg(windows)]
        let (start_with_windows, startup_error) = match crate::startup::enabled() {
            Ok(enabled) => (enabled, None),
            Err(error) => (false, Some(error)),
        };
        let (cloud_settings, cloud_error) = match crate::cloud::Settings::load() {
            Ok(settings) => (settings, None),
            Err(error) => (crate::cloud::Settings::default(), Some(error)),
        };
        #[cfg(windows)]
        let (hotkey, settings_error) = match crate::hotkey::load() {
            Ok(hotkey) => (hotkey, None),
            Err(error) => (crate::hotkey::Hotkey::default(), Some(error)),
        };
        #[cfg(windows)]
        let ready_message = if crate::session::current().hotkey_enabled {
            format!("Ready. Press {} or Capture.", hotkey.label())
        } else {
            "Ready. Use Capture in this isolated session.".into()
        };
        #[cfg(not(windows))]
        let ready_message = "Ready. Press Ctrl+Alt+Print Screen or Capture.".into();
        let state = Arc::new(Self {
            started: Instant::now(),
            #[cfg(windows)]
            tool2phone_image: Mutex::new(None),
            #[cfg(windows)]
            tool2phone_enabled: AtomicBool::new(cloud_settings.tool2phone_enabled),
            #[cfg(windows)]
            tool2phone_listening: AtomicBool::new(false),
            #[cfg(windows)]
            tool2phone_waiting: AtomicBool::new(false),
            #[cfg(windows)]
            tool2phone_generation: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            #[cfg(windows)]
            update_check: AtomicBool::new(false),
            #[cfg(windows)]
            update_download: AtomicBool::new(false),
            #[cfg(windows)]
            update_restart: AtomicBool::new(false),
            #[cfg(windows)]
            tray_available: AtomicBool::new(false),
            #[cfg(windows)]
            show_window: AtomicBool::new(false),
            view: Mutex::new(View {
                #[cfg(windows)]
                updates: crate::updater::initialize(),
                #[cfg(windows)]
                start_with_windows,
                #[cfg(windows)]
                startup_message: startup_error
                    .as_ref()
                    .map(|error| format!("Could not read Windows startup settings: {error}"))
                    .unwrap_or_default(),
                #[cfg(windows)]
                hotkey,
                #[cfg(windows)]
                recording_hotkey: false,
                #[cfg(windows)]
                hotkey_candidate: None,
                #[cfg(windows)]
                pending_hotkey: None,
                #[cfg(windows)]
                hotkey_message: if crate::session::current().hotkey_enabled {
                    String::new()
                } else {
                    "Global shortcut is off here. Use Capture, or restart with --enable-session-hotkey to opt in.".into()
                },
                #[cfg(windows)]
                tool2phone_active: false,
                #[cfg(windows)]
                tool2phone_message: String::new(),
                #[cfg(windows)]
                notification_message: String::new(),
                #[cfg(windows)]
                tool2phone_shortcut_at: None,
                #[cfg(windows)]
                tool2phone_shortcut_count: 0,
                #[cfg(windows)]
                tool2phone_popup_until: None,
                receiving_only: false,
                incoming_message: String::new(),
                last_received: None,
                capture_mode: CaptureMode::Screen,
                all_screens: false,
                capture_position: None,
                #[cfg(windows)]
                capture_visibility: CaptureVisibility::Visible,
                status: ready_message,
                network: String::new(),
                url: String::new(),
                qr: None,
                ip_qr: None,
                use_ip_address: false,
                can_use_cloud: false,
                client_connected: false,
                image_opened_at: None,
                share_last_activity: None,
                cloud_active: false,
                cloud_settings,
                cloud_message: String::new(),
                saved_path: None,
                ip_url: String::new(),
                logs: VecDeque::new(),
                log_revision: 0,
                busy: false,
                finished: false,
            }),
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            cloud_requested: AtomicBool::new(false),
            receive_requested: AtomicBool::new(false),
            incoming_uploads: Arc::new(tokio::sync::Semaphore::new(2)),
            saved_copies: crate::cloud::SavedCopies::default(),
        });
        #[cfg(windows)]
        state.log(&crate::session::current().notice);
        #[cfg(windows)]
        if let Some(error) = settings_error {
            state.log(format!(
                "Could not load saved shortcut; using the default: {error}"
            ));
        }
        if let Some(error) = cloud_error {
            state.log(format!("Could not load sharing settings: {error}"));
        }
        state
    }
    #[cfg(windows)]
    pub fn set_start_with_windows(&self, enabled: bool) {
        let result = crate::startup::set_enabled(enabled);
        let message = match result {
            Ok(()) => {
                self.view.lock().unwrap().start_with_windows = enabled;
                if enabled {
                    "Starts in the tray when you sign in to Windows. Keep this EXE at its current location.".into()
                } else {
                    "Start with Windows is off.".into()
                }
            }
            Err(error) => format!("Could not change Windows startup: {error}"),
        };
        self.view.lock().unwrap().startup_message = message.clone();
        self.log(message);
    }

    pub fn log(&self, message: impl AsRef<str>) {
        let elapsed = self.started.elapsed().as_secs();
        let line = format!(
            "{:02}:{:02}  {}",
            elapsed / 60,
            elapsed % 60,
            message.as_ref()
        );
        let mut view = self.view.lock().unwrap();
        if view.logs.len() == 200 {
            view.logs.pop_front();
        }
        view.logs.push_back(line);
        view.log_revision += 1;
    }
    pub fn update_cloud_settings(&self, update: impl FnOnce(&mut crate::cloud::Settings)) {
        let settings = {
            let mut view = self.view.lock().unwrap();
            update(&mut view.cloud_settings);
            view.cloud_settings.timeout_minutes =
                view.cloud_settings.timeout_minutes.clamp(1, 1440);
            view.cloud_settings.share_idle_minutes =
                view.cloud_settings.share_idle_minutes.clamp(1, 1440);
            view.cloud_settings.clone()
        };
        self.saved_copies.update_policy(&settings);
        self.view.lock().unwrap().cloud_message = match settings.save() {
            Ok(()) => "Sharing settings saved.".into(),
            Err(error) => format!("Settings active for this session; could not save: {error}"),
        };
    }
    pub fn set_cloud_link(&self, link: String, folder: bool) {
        let validated = crate::cloud::validate_link(&link).and_then(|link| {
            let qr = QrCode::new(link.as_bytes())
                .map_err(|_| "The sharing link is too long for a QR code".to_string())?;
            Ok((link, qr))
        });
        let mut view = self.view.lock().unwrap();
        match validated {
            Ok((link, qr)) if view.cloud_active && view.saved_path.is_some() => {
                view.share_last_activity = Some(std::time::SystemTime::now());
                view.qr = Some(qr);
                view.ip_qr = None;
                view.ip_url.clear();
                view.use_ip_address = false;
                view.url = link;
                view.network = if folder {
                    "Shared cloud folder"
                } else {
                    "Cloud image link"
                }
                .into();
                view.cloud_message = if folder {
                    "Scan to open the shared folder after the new image has synced."
                } else {
                    "Scan this provider link to open the image on your phone."
                }
                .into();
            }
            Ok(_) => {}
            Err(error) => view.cloud_message = error,
        }
    }
    pub fn mark_image_opened(&self, cloud: bool) {
        let (path, settings) = {
            let mut view = self.view.lock().unwrap();
            if view.cloud_active != cloud
                || view.image_opened_at.is_some()
                || (cloud && view.saved_path.is_none())
                || (!cloud && view.qr.is_none())
            {
                return;
            }
            view.image_opened_at = Some(Instant::now());
            view.share_last_activity = Some(std::time::SystemTime::now());
            view.client_connected = true;
            view.status = if cloud {
                "Image opened on phone — confirmed by you. Cleanup is now armed."
            } else {
                "Image opened on phone. The browser confirmed the image loaded."
            }
            .into();
            (view.saved_path.clone(), view.cloud_settings.clone())
        };
        if let Some(path) = path {
            self.saved_copies.mark_opened(&path, &settings);
        }
        self.log(if cloud {
            "User confirmed the cloud image was opened on the phone."
        } else {
            "Remote browser confirmed that the image loaded and was visible."
        });
        if settings.delete_after_timeout {
            self.log(format!(
                "Screenshot cleanup countdown started: {} minute(s) after opening.",
                settings.timeout_minutes
            ));
        }
    }
    pub fn record_share_activity(&self) {
        self.view.lock().unwrap().share_last_activity = Some(std::time::SystemTime::now());
    }
    pub fn share_idle_expired(&self) -> bool {
        let view = self.view.lock().unwrap();
        view.cloud_settings.stop_sharing_when_idle
            && view.share_last_activity.is_some_and(|at| {
                at.elapsed().is_ok_and(|elapsed| {
                    elapsed.as_secs() >= view.cloud_settings.share_idle_minutes.clamp(1, 1440) * 60
                })
            })
    }
    pub fn image_expired(&self) -> bool {
        let view = self.view.lock().unwrap();
        view.cloud_settings.delete_after_timeout
            && view.image_opened_at.is_some_and(|opened| {
                opened.elapsed().as_secs()
                    >= view.cloud_settings.timeout_minutes.clamp(1, 1440) * 60
            })
    }
    fn cleanup_copies(&self, closing: bool) {
        for (path, result) in self.saved_copies.cleanup(closing) {
            match result {
                Ok(()) => {
                    let mut view = self.view.lock().unwrap();
                    if view.saved_path.as_ref() == Some(&path) {
                        view.saved_path = None;
                        view.qr = None;
                        view.url.clear();
                        view.status = "The saved screenshot copy was deleted.".into();
                    }
                    drop(view);
                    self.log(format!(
                        "Deleted saved screenshot copy {}.",
                        crate::cloud::filename(&path)
                    ));
                }
                Err(error) => self.log(format!(
                    "Could not delete screenshot copy {}: {error}",
                    crate::cloud::filename(&path)
                )),
            }
        }
    }
    pub fn request_receive(&self, sender: &Sender<()>) {
        let mut view = self.view.lock().unwrap();
        if view.busy || view.finished {
            return;
        }
        #[cfg(windows)]
        if view.recording_hotkey {
            return;
        }
        self.receive_requested.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        {
            view.tool2phone_active = false;
            view.tool2phone_popup_until = None;
        }
        view.receiving_only = true;
        view.busy = true;
        if sender.send(()).is_err() {
            self.receive_requested.store(false, Ordering::Relaxed);
            view.receiving_only = false;
            view.busy = false;
        }
    }
    pub fn request_capture(&self, sender: &Sender<()>, position: Option<(i32, i32)>) {
        let mut view = self.view.lock().unwrap();
        if view.busy || view.finished {
            return;
        }
        #[cfg(windows)]
        if view.recording_hotkey || view.cloud_settings.tool2phone_enabled {
            return;
        }
        view.capture_position = position;
        if sender.send(()).is_ok() {
            view.busy = true;
        }
    }
    #[cfg(windows)]
    fn change_tool2phone_mode(&self, enabled: bool) -> Option<crate::cloud::Settings> {
        let mut view = self.view.lock().unwrap();
        if view.busy
            || view.finished
            || view.recording_hotkey
            || view.cloud_settings.tool2phone_enabled == enabled
        {
            return None;
        }
        self.tool2phone_generation.fetch_add(1, Ordering::Relaxed);
        self.tool2phone_waiting.store(false, Ordering::Relaxed);
        self.tool2phone_enabled.store(enabled, Ordering::Relaxed);
        view.cloud_settings.tool2phone_enabled = enabled;
        view.tool2phone_popup_until = None;
        view.tool2phone_shortcut_at = None;
        view.tool2phone_shortcut_count = 0;
        view.status = if enabled {
            "Press Win+Shift+S, finish your snip, then scan the QR code.".into()
        } else {
            format!("Ready. Press {} or Capture.", view.hotkey.label())
        };
        Some(view.cloud_settings.clone())
    }
    #[cfg(windows)]
    pub fn select_tool2phone_mode(&self, enabled: bool) {
        if let Some(settings) = self.change_tool2phone_mode(enabled) {
            if let Err(error) = settings.save() {
                self.view.lock().unwrap().cloud_message =
                    format!("Mode active for this session; could not save: {error}");
            }
            self.log(if enabled {
                "Tool2Phone mode selected. Waiting for Windows Snipping Tool."
            } else {
                "Snip2Phone mode selected. Native capture is available."
            });
        }
    }
    #[cfg(windows)]
    pub fn show_qr_notification(&self) {
        let mut view = self.view.lock().unwrap();
        if view.qr.is_some() {
            view.share_last_activity = Some(std::time::SystemTime::now());
            view.tool2phone_popup_until = Some(Instant::now() + crate::tool2phone::POPUP_TIME);
            view.notification_message = "Preparing Windows QR notification…".into();
        }
    }
}
pub(crate) struct Ui {
    pub state: Arc<State>,
    #[cfg(windows)]
    window: Option<std::thread::JoinHandle<()>>,
    #[cfg(windows)]
    notifications: Option<std::thread::JoinHandle<()>>,
}
impl Ui {
    pub fn new(capture: Sender<()>, start_hidden: bool) -> Self {
        let state = State::new();
        #[cfg(windows)]
        crate::updater::start(state.clone());
        #[cfg(windows)]
        let notifications = Some(crate::toast::start(state.clone()));
        let cleanup_state = state.clone();
        std::thread::spawn(move || {
            while !cleanup_state.closed.load(Ordering::Relaxed) {
                cleanup_state.cleanup_copies(false);
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
        #[cfg(windows)]
        let window = {
            let state = state.clone();
            Some(std::thread::spawn(move || {
                if let Err(error) = native::run(state.clone(), capture, start_hidden) {
                    eprintln!("Could not open Snip2Phone window: {error}");
                    state.closed.store(true, Ordering::Relaxed);
                }
            }))
        };
        #[cfg(not(windows))]
        let _ = (capture, start_hidden);
        Self {
            state,
            #[cfg(windows)]
            window,
            #[cfg(windows)]
            notifications,
        }
    }
    pub fn status(&self, message: impl Into<String>, busy: bool) {
        let message = message.into();
        self.state.log(&message);
        let mut view = self.state.view.lock().unwrap();
        view.status = message;
        view.busy = busy;
        view.receiving_only &= busy;
        view.qr = None;
        view.ip_qr = None;
        view.can_use_cloud = false;
        view.client_connected = false;
        view.image_opened_at = None;
        view.share_last_activity = None;
        view.cloud_active = false;
        view.saved_path = None;
        view.ip_url.clear();
        view.network.clear();
        view.url.clear();
        #[cfg(windows)]
        view.notification_message.clear();
    }
    pub fn ready(&self, network: &str, url: String, ip_url: String) -> Result<(), String> {
        let qr = QrCode::new(url.as_bytes()).map_err(|error| error.to_string())?;
        let ip_qr = QrCode::new(ip_url.as_bytes()).map_err(|error| error.to_string())?;
        let mut view = self.state.view.lock().unwrap();
        view.status = if view.receiving_only { "Scan to send images, videos or text from your phone to this computer." } else { "Keep your phone on the same local network and scan to open your image or send something back." }.into();
        view.network = network.into();
        view.ip_qr = Some(ip_qr);
        view.ip_url = ip_url;
        view.use_ip_address = false;
        view.cloud_active = false;
        view.can_use_cloud = !view.receiving_only;
        view.client_connected = false;
        view.image_opened_at = None;
        view.url = url;
        view.qr = Some(qr);
        view.share_last_activity = Some(std::time::SystemTime::now());
        #[cfg(windows)]
        if !view.receiving_only {
            view.tool2phone_popup_until = Some(Instant::now() + crate::tool2phone::POPUP_TIME);
            view.notification_message = "QR ready. Windows notification queued…".into();
        }
        Ok(())
    }
    pub fn closed(&self) -> bool {
        self.state.closed.load(Ordering::Relaxed)
    }
    pub async fn prepare_capture(&self) -> Result<(), String> {
        #[cfg(windows)]
        {
            self.state.view.lock().unwrap().capture_visibility =
                CaptureVisibility::MinimizeRequested;
            let started = Instant::now();
            loop {
                if self.closed() {
                    return Err("Capture cancelled because the window closed".into());
                }
                if self.state.view.lock().unwrap().capture_visibility
                    == CaptureVisibility::Minimized
                {
                    break;
                }
                if started.elapsed() > std::time::Duration::from_secs(3) {
                    return Err("Could not minimize the app for capture".into());
                }
                tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            }
            // Let the minimize animation finish before showing the selector.
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        Ok(())
    }
    pub fn restore_after_capture(&self) {
        #[cfg(windows)]
        {
            self.state.view.lock().unwrap().capture_visibility =
                CaptureVisibility::RestoreRequested;
        }
    }
    pub fn reset_stop(&self) {
        self.state.stop.store(false, Ordering::Relaxed);
        self.state.cloud_requested.store(false, Ordering::Relaxed);
    }
    pub async fn cloud_requested(&self) {
        loop {
            if self.state.cloud_requested.swap(false, Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    pub async fn offer_cloud(&self, message: String) -> bool {
        self.status(message, true);
        self.state.view.lock().unwrap().can_use_cloud = true;
        self.state.record_share_activity();
        tokio::select! {
            _ = self.cloud_requested() => true,
            _ = self.cancelled() => false,
            _ = self.idle_timeout() => { self.status("Sharing timed out. Ready for another capture.", false); false },
        }
    }
    pub async fn idle_timeout(&self) {
        loop {
            // Let an in-progress phone upload finish before returning to capture.
            if self.state.share_idle_expired()
                && self.state.incoming_uploads.available_permits() == 2
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    }
    pub async fn cancelled(&self) {
        loop {
            if self.closed() || self.state.stop.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    pub fn wait(mut self) {
        self.state.view.lock().unwrap().finished = true;
        #[cfg(windows)]
        if let Some(window) = self.window.take() {
            let _ = window.join();
        }
        self.state.closed.store(true, Ordering::Relaxed);
        #[cfg(windows)]
        if let Some(notifications) = self.notifications.take() {
            let _ = notifications.join();
        }
        #[cfg(not(windows))]
        let _ = &mut self;
        self.state.closed.store(true, Ordering::Relaxed);
        self.state.cleanup_copies(true);
    }
}
#[cfg(windows)]
#[path = "ui/gpui_window.rs"]
mod native;
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn idle_sharing_expires_unopened_waits_for_uploads_and_returns_to_capture() {
        let state = State::new();
        let ui = Ui {
            state: state.clone(),
            #[cfg(windows)]
            window: None,
            #[cfg(windows)]
            notifications: None,
        };
        ui.ready(
            "Test",
            "http://test.local/".into(),
            "http://192.168.1.2/".into(),
        )
        .unwrap();
        {
            let mut view = state.view.lock().unwrap();
            view.busy = true;
            view.cloud_settings.stop_sharing_when_idle = true;
            view.cloud_settings.share_idle_minutes = 1;
            view.share_last_activity =
                Some(std::time::SystemTime::now() - std::time::Duration::from_secs(61));
        }
        assert!(state.share_idle_expired());
        assert!(!state.image_expired()); // independent of phone opening/deletion
        let permit = state.incoming_uploads.acquire().await.unwrap();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), ui.idle_timeout())
                .await
                .is_err()
        );
        state.record_share_activity(); // completed transfer starts a fresh idle period
        drop(permit);
        assert!(!state.share_idle_expired());
        {
            let mut view = state.view.lock().unwrap();
            view.share_last_activity =
                Some(std::time::SystemTime::now() - std::time::Duration::from_secs(61));
            view.cloud_settings.stop_sharing_when_idle = false;
        }
        assert!(!state.share_idle_expired());
        state
            .view
            .lock()
            .unwrap()
            .cloud_settings
            .stop_sharing_when_idle = true;
        ui.idle_timeout().await;
        ui.status("Sharing timed out. Ready for another capture.", false);
        let view = state.view.lock().unwrap();
        assert!(!view.busy);
        assert!(view.qr.is_none() && view.url.is_empty());
        assert!(view.share_last_activity.is_none());
    }
    #[cfg(windows)]
    #[test]
    fn qr_readiness_starts_a_fresh_toast_lifetime_for_either_capture_mode() {
        for tool_mode in [false, true] {
            let state = State::new();
            {
                let mut view = state.view.lock().unwrap();
                view.cloud_settings.tool2phone_enabled = tool_mode;
                view.tool2phone_active = tool_mode;
                view.tool2phone_popup_until = None; // prior encoding/network delay
            }
            let ui = Ui {
                state: state.clone(),
                window: None,
                notifications: None,
            };
            let before = Instant::now();
            ui.ready(
                "Test",
                "http://test.local:8080/".into(),
                "http://192.168.1.2:8080/".into(),
            )
            .unwrap();
            assert!(
                state.view.lock().unwrap().tool2phone_popup_until.unwrap()
                    >= before + crate::tool2phone::POPUP_TIME
            );
            state.view.lock().unwrap().tool2phone_popup_until =
                Some(before - std::time::Duration::from_secs(1));
            state.show_qr_notification();
            assert!(state.view.lock().unwrap().tool2phone_popup_until.unwrap() > before);
        }
    }
    #[test]
    fn lan_timeout_waits_for_open_confirmation_and_repeated_opens_do_not_reset_it() {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.cloud_settings.delete_after_timeout = true;
            view.cloud_settings.timeout_minutes = 1;
            view.qr = Some(QrCode::new(b"http://image.local/").unwrap());
        }
        assert!(!state.image_expired());
        state.mark_image_opened(false);
        assert!(!state.image_expired());
        let expired_open = Instant::now() - std::time::Duration::from_secs(61);
        state.view.lock().unwrap().image_opened_at = Some(expired_open);
        state.mark_image_opened(false);
        assert!(state.image_expired());
        assert_eq!(
            state.view.lock().unwrap().image_opened_at,
            Some(expired_open)
        );
    }

    #[test]
    fn cloud_link_cannot_replace_a_lan_qr_or_start_a_cloud_share() {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.url = "http://snip2phone.local:8080/".into();
            view.qr = Some(QrCode::new(view.url.as_bytes()).unwrap());
        }
        state.set_cloud_link("https://example.invalid/shared-image".into(), false);
        let view = state.view.lock().unwrap();
        assert_eq!(view.url, "http://snip2phone.local:8080/");
        assert!(!view.cloud_active);
        assert!(!state.cloud_requested.load(Ordering::Relaxed));
        assert!(view.saved_path.is_none());
    }
    #[test]
    fn cloud_qr_requires_an_owned_copy_and_a_valid_provider_link() {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.cloud_active = true;
            view.saved_path = Some("generated-copy.png".into());
        }
        state.set_cloud_link("C:/cloud/generated-copy.png".into(), false);
        assert!(state.view.lock().unwrap().qr.is_none());
        state.set_cloud_link("https://example.invalid/shared-image".into(), false);
        let view = state.view.lock().unwrap();
        assert_eq!(view.url, "https://example.invalid/shared-image");
        assert!(view.qr.is_some());
        assert_eq!(view.network, "Cloud image link");
    }
    #[test]
    fn capture_request_keeps_the_original_mouse_position_while_busy() {
        let state = State::new();
        #[cfg(windows)]
        {
            state.view.lock().unwrap().cloud_settings.tool2phone_enabled = false;
        }
        assert!(!state.view.lock().unwrap().all_screens);
        let (sender, receiver) = std::sync::mpsc::channel();
        state.request_capture(&sender, Some((-1200, 600)));
        state.request_capture(&sender, Some((400, 400)));
        let view = state.view.lock().unwrap();
        assert_eq!(view.capture_position, Some((-1200, 600)));
        assert!(view.busy);
        assert!(receiver.try_recv().is_ok());
        assert!(receiver.try_recv().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn tool_mode_cancels_pending_work_blocks_native_capture_and_preserves_capture_preferences() {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.cloud_settings.tool2phone_enabled = false;
            view.capture_mode = CaptureMode::Window;
            view.all_screens = true;
        }
        let generation = state.tool2phone_generation.load(Ordering::Relaxed);
        state.tool2phone_waiting.store(true, Ordering::Relaxed);
        assert!(
            state
                .change_tool2phone_mode(true)
                .unwrap()
                .tool2phone_enabled
        );
        assert!(state.tool2phone_enabled.load(Ordering::Relaxed));
        assert!(!state.tool2phone_waiting.load(Ordering::Relaxed));
        assert_ne!(
            state.tool2phone_generation.load(Ordering::Relaxed),
            generation
        );
        let (sender, receiver) = std::sync::mpsc::channel();
        state.request_capture(&sender, Some((1, 2)));
        assert!(receiver.try_recv().is_err());
        state.view.lock().unwrap().busy = true;
        assert!(state.change_tool2phone_mode(false).is_none());
        assert!(state.tool2phone_enabled.load(Ordering::Relaxed));
        state.view.lock().unwrap().busy = false;
        assert!(
            !state
                .change_tool2phone_mode(false)
                .unwrap()
                .tool2phone_enabled
        );
        {
            let view = state.view.lock().unwrap();
            assert!(view.capture_mode == CaptureMode::Window && view.all_screens);
        }
        state.request_capture(&sender, Some((1, 2)));
        assert!(receiver.try_recv().is_ok());
    }
}
