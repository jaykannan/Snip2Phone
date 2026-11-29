//! Native, transient Tool2Phone QR notifications. No screenshot is written here.
use crate::ui::State;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::{DateTime, IReference, PropertyValue, TypedEventHandler},
    UI::Notifications::{
        NotificationSetting, ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification,
        ToastNotificationManager, ToastNotificationPriority, ToastNotifier,
    },
    Win32::{
        Foundation::{CLASS_E_NOAGGREGATION, E_POINTER, PROPERTYKEY},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoRegisterClassObject,
                CoRevokeClassObject, IClassFactory, IClassFactory_Impl, IPersistFile,
                REGCLS_MULTIPLEUSE,
                StructuredStorage::{InitPropVariantFromCLSID, PROPVARIANT},
            },
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::{
            Notifications::{
                INotificationActivationCallback, INotificationActivationCallback_Impl,
                NOTIFICATION_USER_INPUT_DATA,
            },
            Shell::{
                IShellLinkW,
                PropertiesSystem::{IPropertyStore, PSCoerceToCanonicalValue},
                ShellLink,
            },
        },
    },
    core::{GUID, HSTRING, Interface, implement},
};

const TAG: &str = "tool2phone-qr";
const GROUP: &str = "share";
const APP_ID_KEY: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
const ACTIVATOR_KEY: PROPERTYKEY = PROPERTYKEY {
    fmtid: APP_ID_KEY.fmtid,
    pid: 26,
};

fn activator_id(identity: &str) -> GUID {
    let bytes = Sha256::digest(format!("Snip2Phone.NotificationActivator.{identity}").as_bytes());
    GUID::from_u128(u128::from_be_bytes(bytes[..16].try_into().unwrap()))
}

#[implement(INotificationActivationCallback)]
struct Activator {
    state: Arc<State>,
}
impl INotificationActivationCallback_Impl for Activator_Impl {
    fn Activate(
        &self,
        _: &windows::core::PCWSTR,
        _: &windows::core::PCWSTR,
        _: *const NOTIFICATION_USER_INPUT_DATA,
        _: u32,
    ) -> windows::core::Result<()> {
        self.state.show_window.store(true, Ordering::Relaxed);
        self.state
            .log("Windows QR notification activated; opening the sharing window.");
        Ok(())
    }
}
#[implement(IClassFactory)]
struct ActivatorFactory {
    state: Arc<State>,
}
impl IClassFactory_Impl for ActivatorFactory_Impl {
    fn CreateInstance(
        &self,
        outer: windows::core::Ref<windows::core::IUnknown>,
        iid: *const GUID,
        object: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        if iid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *object = std::ptr::null_mut();
        }
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let callback: INotificationActivationCallback = Activator {
            state: self.state.clone(),
        }
        .into();
        unsafe { callback.query(iid, object).ok() }
    }
    fn LockServer(&self, _: windows::core::BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}
struct RegisteredActivator {
    cookie: Option<u32>,
    registry: OwnedRegistration,
    command: String,
}
impl Drop for RegisteredActivator {
    fn drop(&mut self) {
        if let Some(cookie) = self.cookie {
            unsafe {
                let _ = CoRevokeClassObject(cookie);
            }
        }
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let child = format!(r"{}\LocalServer32", self.registry.path);
        if root
            .open_subkey(&child)
            .and_then(|key| key.get_value::<String, _>(""))
            .ok()
            .as_deref()
            == Some(self.command.as_str())
        {
            let _ = root.delete_subkey(child);
        }
    }
}

fn sender_identity(data_dir: &Path, test: bool) -> String {
    let digest = Sha256::digest(
        format!(
            "{}:{}",
            data_dir.to_string_lossy(),
            if test { "test" } else { "share" }
        )
        .as_bytes(),
    );
    format!("{digest:x}")[..16].to_string()
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn content(image_uri: &str) -> String {
    // An inline image keeps the complete square/quiet zone; a hero image crops.
    format!(
        "<toast duration=\"long\"><visual><binding template=\"ToastGeneric\"><text>Tool2Phone · Scan to open your snip</text><text>Keep your phone on the same network. Click this notification for sharing options.</text><group><subgroup hint-weight=\"1\"/><subgroup hint-weight=\"4\"><image src=\"{}\" hint-crop=\"none\" alt=\"QR code for your Windows snip\"/></subgroup><subgroup hint-weight=\"1\"/></group></binding></visual><audio silent=\"true\"/></toast>",
        escape(image_uri)
    )
}
fn write_qr(url: &str, path: &Path) -> Result<(), String> {
    qrcode::QrCode::new(url.as_bytes())
        .map_err(|e| e.to_string())?
        .render::<image::Luma<u8>>()
        .quiet_zone(true)
        .min_dimensions(384, 384)
        .build()
        .save(path)
        .map_err(|e| e.to_string())
}

struct DesktopToasts {
    notifier: ToastNotifier,
    app_id: HSTRING,
    _shortcut: OwnedShortcut,
    _registration: OwnedRegistration,
    _activator: RegisteredActivator,
    images: tempfile::TempDir,
    current: Option<(ToastNotification, tempfile::NamedTempFile)>,
}
struct OwnedRegistration {
    path: String,
    owner: String,
}
impl Drop for OwnedRegistration {
    fn drop(&mut self) {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        if root
            .open_subkey(&self.path)
            .and_then(|key| key.get_value::<String, _>("Snip2PhoneOwner"))
            .ok()
            .as_deref()
            == Some(self.owner.as_str())
        {
            let _ = root.delete_subkey(&self.path);
        }
    }
}
struct OwnedShortcut(PathBuf);
impl Drop for OwnedShortcut {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        if let Some(parent) = self.0.parent() {
            let _ = std::fs::remove_dir(parent);
            if let Some(root) = parent.parent()
                && root
                    .file_name()
                    .is_some_and(|name| name == "Snip2Phone Notifications")
            {
                let _ = std::fs::remove_dir(root);
            }
        }
    }
}
impl DesktopToasts {
    fn new(test: bool, state: Arc<State>) -> Result<Self, String> {
        let session = crate::session::current();
        let identity = sender_identity(&session.data_dir, test);
        let app_id = HSTRING::from(format!("JayKannan.Snip2Phone.Tool2Phone.{identity}"));
        let clsid = activator_id(&identity);
        unsafe { windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&app_id) }
            .map_err(|e| format!("set notification identity: {e}"))?;
        let folder = PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA is unavailable")?)
            .join("Microsoft/Windows/Start Menu/Programs/Snip2Phone Notifications")
            .join(&identity);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        // A separate, owned shortcut supplies the AUMID required for desktop
        // toasts. Never edit the MSI's shortcut or another session's identity.
        let shortcut = OwnedShortcut(folder.join(format!("Tool2Phone ({}).lnk", session.label)));
        let executable = std::env::current_exe().map_err(|e| e.to_string())?;
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
            let exe = HSTRING::from(executable.to_string_lossy().as_ref());
            link.SetPath(&exe).map_err(|e| e.to_string())?;
            link.SetArguments(windows::core::w!("--show"))
                .map_err(|e| e.to_string())?;
            link.SetIconLocation(&exe, 0).map_err(|e| e.to_string())?;
            let properties: IPropertyStore = link.cast().map_err(|e| e.to_string())?;
            let mut value = PROPVARIANT::from(app_id.to_string_lossy().as_str());
            PSCoerceToCanonicalValue(&APP_ID_KEY, &mut value)
                .map_err(|e| format!("shortcut property type: {e}"))?;
            properties
                .SetValue(&APP_ID_KEY, &value)
                .map_err(|e| e.to_string())?;
            properties
                .SetValue(
                    &ACTIVATOR_KEY,
                    &InitPropVariantFromCLSID(&clsid).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
            properties.Commit().map_err(|e| e.to_string())?;
            let file: IPersistFile = link.cast().map_err(|e| e.to_string())?;
            file.Save(&HSTRING::from(shortcut.0.to_string_lossy().as_ref()), true)
                .map_err(|e| e.to_string())?;
            use windows::Win32::UI::Shell::{
                SHCNE_CREATE, SHCNF_FLUSH, SHCNF_PATHW, SHChangeNotify,
            };
            let path = HSTRING::from(shortcut.0.to_string_lossy().as_ref());
            SHChangeNotify(
                SHCNE_CREATE,
                SHCNF_PATHW | SHCNF_FLUSH,
                Some(path.as_ptr().cast()),
                None,
            );
        }
        let root = session.data_dir.join("notifications");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let images = tempfile::Builder::new()
            .prefix("qr-")
            .tempdir_in(root)
            .map_err(|e| e.to_string())?;
        let icon = images.path().join("icon.png");
        std::fs::write(&icon, include_bytes!("../assets/snip2phone.png"))
            .map_err(|e| e.to_string())?;
        use winreg::{
            RegKey,
            enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_VOLATILE},
        };
        let registration_path = format!(
            r"Software\Classes\AppUserModelId\{}",
            app_id.to_string_lossy()
        );
        let owner = executable.to_string_lossy().to_string();
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_options_flags(
                &registration_path,
                REG_OPTION_VOLATILE,
                KEY_READ | KEY_WRITE,
            )
            .map_err(|e| format!("register toast sender: {e}"))?;
        if let Ok(existing) = key.get_value::<String, _>("Snip2PhoneOwner")
            && existing != owner
        {
            return Err("Notification identity belongs to another executable".into());
        }
        key.set_value("Snip2PhoneOwner", &owner)
            .map_err(|e| e.to_string())?;
        let registration = OwnedRegistration {
            path: registration_path,
            owner,
        };
        key.set_value("DisplayName", &format!("Tool2Phone · {}", session.label))
            .map_err(|e| e.to_string())?;
        key.set_value("IconUri", &icon.to_string_lossy().as_ref())
            .map_err(|e| e.to_string())?;
        key.set_value("CustomActivator", &format!("{{{clsid:?}}}"))
            .map_err(|e| e.to_string())?;
        drop(key);
        let com_path = format!(r"Software\Classes\CLSID\{{{clsid:?}}}");
        let (com_key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_options_flags(&com_path, REG_OPTION_VOLATILE, KEY_READ | KEY_WRITE)
            .map_err(|e| e.to_string())?;
        if let Ok(existing) = com_key.get_value::<String, _>("Snip2PhoneOwner")
            && existing != executable.to_string_lossy()
        {
            return Err("Notification activator belongs to another executable".into());
        }
        com_key
            .set_value("Snip2PhoneOwner", &executable.to_string_lossy().as_ref())
            .map_err(|e| e.to_string())?;
        let com_registration = OwnedRegistration {
            path: com_path,
            owner: executable.to_string_lossy().to_string(),
        };
        let (server, _) = com_key
            .create_subkey_with_options_flags(
                "LocalServer32",
                REG_OPTION_VOLATILE,
                KEY_READ | KEY_WRITE,
            )
            .map_err(|e| e.to_string())?;
        let command = format!("\"{}\" --show --toast-activated", executable.display());
        server.set_value("", &command).map_err(|e| e.to_string())?;
        drop((server, com_key));
        let factory: IClassFactory = ActivatorFactory { state }.into();
        let mut activator = RegisteredActivator {
            cookie: None,
            registry: com_registration,
            command,
        };
        activator.cookie = Some(
            unsafe {
                CoRegisterClassObject(&clsid, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
            }
            .map_err(|e| format!("register Windows toast activator: {e}"))?,
        );
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app_id)
            .map_err(|e| format!("create notifier: {e}"))?;
        Ok(Self {
            notifier,
            app_id,
            _shortcut: shortcut,
            _registration: registration,
            _activator: activator,
            images,
            current: None,
        })
    }
    fn hide(&mut self) {
        if let Some((toast, image)) = self.current.take() {
            let _ = self.notifier.Hide(&toast);
            if let Ok(history) = ToastNotificationManager::History() {
                let _ = history.RemoveGroupedTagWithId(&TAG.into(), &GROUP.into(), &self.app_id);
            }
            drop(image);
        }
    }
    fn show(&mut self, url: &str, state: Arc<State>, remaining: Duration) -> Result<(), String> {
        self.hide();
        // Setting was unavailable for a new unpackaged sender in native testing,
        // while Show succeeded and history confirmed delivery. Allow first use.
        if let Ok(setting) = self.notifier.Setting()
            && setting != NotificationSetting::Enabled
        {
            return Err(format!(
                "Windows notifications are disabled ({setting:?}). Enable notifications for this app in Windows Settings."
            ));
        }
        let image = tempfile::Builder::new()
            .prefix("share-")
            .suffix(".png")
            .tempfile_in(self.images.path())
            .map_err(|e| e.to_string())?;
        write_qr(url, image.path())?;
        let uri = url::Url::from_file_path(image.path())
            .map_err(|_| "Could not create the QR image URI")?;
        let document = XmlDocument::new().map_err(|e| e.to_string())?;
        document
            .LoadXml(&HSTRING::from(content(uri.as_str())))
            .map_err(|e| e.to_string())?;
        let toast =
            ToastNotification::CreateToastNotification(&document).map_err(|e| e.to_string())?;
        toast.SetTag(&TAG.into()).map_err(|e| e.to_string())?;
        toast.SetGroup(&GROUP.into()).map_err(|e| e.to_string())?;
        toast.SetSuppressPopup(false).map_err(|e| e.to_string())?;
        toast
            .SetPriority(ToastNotificationPriority::High)
            .map_err(|e| e.to_string())?;
        let ticks = (SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
            / 100
            + remaining.as_nanos() / 100
            + 116_444_736_000_000_000) as i64;
        let expiry: IReference<DateTime> = PropertyValue::CreateDateTime(DateTime {
            UniversalTime: ticks,
        })
        .and_then(|value| value.cast())
        .map_err(|e| e.to_string())?;
        toast
            .SetExpirationTime(&expiry)
            .map_err(|e| e.to_string())?;
        let activate_state = state.clone();
        toast
            .Activated(&TypedEventHandler::new(move |_, _| {
                activate_state.show_window.store(true, Ordering::Relaxed);
                Ok(())
            }))
            .map_err(|e| e.to_string())?;
        let failed_state = state.clone();
        toast.Failed(&TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, args| {
            let code = args.as_ref().and_then(|args| args.ErrorCode().ok()).map(|code| format!("{code:?}")).unwrap_or_else(|| "unknown error".into());
            let message = format!("Windows rejected the QR notification ({code}). Check Windows notification settings.");
            failed_state.view.lock().unwrap().notification_message = message.clone();
            failed_state.log(message);
            Ok(())
        })).map_err(|e| e.to_string())?;
        let dismissed_state = state.clone();
        toast
            .Dismissed(&TypedEventHandler::<
                ToastNotification,
                ToastDismissedEventArgs,
            >::new(move |_, args| {
                if let Some(args) = args.as_ref() {
                    dismissed_state.log(format!(
                        "Windows QR notification dismissed: {:?}",
                        args.Reason()
                    ));
                }
                Ok(())
            }))
            .map_err(|e| e.to_string())?;
        let shell_state = unsafe { windows::Win32::UI::Shell::SHQueryUserNotificationState() };
        state.log(format!("QR notification sender: {}; setting: {:?}; Windows presentation state: {shell_state:?}", self.app_id, self.notifier.Setting()));
        const SUBMITTING: &str = "Submitting QR to Windows notifications…";
        state.view.lock().unwrap().notification_message = SUBMITTING.into();
        self.notifier
            .Show(&toast)
            .map_err(|e| format!("show notification: {e}"))?;
        self.current = Some((toast, image));
        {
            let mut view = state.view.lock().unwrap();
            if view.notification_message == SUBMITTING {
                view.notification_message = "QR sent to Windows notifications. If the banner is missing, check Windows notification settings.".into();
            }
        }
        state.log("Submitted Tool2Phone QR to Windows notifications. Windows controls banner placement and Do Not Disturb.");
        Ok(())
    }
}
impl Drop for DesktopToasts {
    fn drop(&mut self) {
        self.hide();
    }
}

fn notification_request(
    view: &mut crate::ui::View,
    waiting: bool,
    now: Instant,
) -> Option<(Instant, String)> {
    if !crate::tool2phone::popup_visible(
        view.qr.is_some() && !waiting,
        &mut view.tool2phone_popup_until,
        now,
    ) {
        return None;
    }
    let until = view.tool2phone_popup_until?;
    if until.saturating_duration_since(now)
        > crate::tool2phone::POPUP_TIME.saturating_sub(Duration::from_millis(750))
    {
        return None;
    }
    Some((
        until,
        if view.use_ip_address {
            view.ip_url.clone()
        } else {
            view.url.clone()
        },
    ))
}

pub(crate) fn start(state: Arc<State>) -> std::thread::JoinHandle<()> {
    // Set the process identity before GPUI creates any windows. Registration
    // files/keys remain lazy and scoped to the first actual notification.
    let identity = sender_identity(&crate::session::current().data_dir, false);
    let app_id = HSTRING::from(format!("JayKannan.Snip2Phone.Tool2Phone.{identity}"));
    if let Err(error) =
        unsafe { windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&app_id) }
    {
        state.log(format!("Could not set notification identity: {error}"));
    }
    std::thread::spawn(move || {
        if let Err(error) = unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            state.log(format!(
                "Could not initialize Windows notifications: {error}"
            ));
            return;
        }
        let mut desktop: Option<DesktopToasts> = None;
        let mut last: Option<(Instant, String)> = None;
        if std::env::args().any(|arg| arg == "--toast-activated") {
            match DesktopToasts::new(false, state.clone()) {
                Ok(registered) => desktop = Some(registered),
                Err(error) => state.log(format!(
                    "Windows toast activation initialization failed: {error}"
                )),
            }
        }
        while !state.closed.load(Ordering::Relaxed) {
            let request = {
                let mut view = state.view.lock().unwrap();
                notification_request(
                    &mut view,
                    state.tool2phone_waiting.load(Ordering::Relaxed),
                    Instant::now(),
                )
            };
            if let Some((until, url)) = request {
                let key = (until, url.clone());
                if last.as_ref() != Some(&key) {
                    last = Some(key);
                    let result = (|| {
                        if desktop.is_none() {
                            desktop = Some(DesktopToasts::new(false, state.clone())?);
                        }
                        desktop.as_mut().unwrap().show(
                            &url,
                            state.clone(),
                            until.saturating_duration_since(Instant::now()),
                        )
                    })();
                    if let Err(error) = result {
                        let message = format!(
                            "QR notification unavailable: {error}. The QR remains in the main window."
                        );
                        state.view.lock().unwrap().notification_message = message.clone();
                        state.log(message);
                    }
                }
            } else if let Some(desktop) = &mut desktop {
                desktop.hide();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        drop(desktop);
        unsafe {
            RoUninitialize();
        }
    })
}

/// A short, sample-only notification test; no screenshot, clipboard or LAN server.
pub(crate) fn smoke_test() -> Result<(), String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    let result = (|| {
        let state = State::new();
        let mut desktop = DesktopToasts::new(true, state.clone())?;
        desktop.show(
            "https://example.invalid/tool2phone-notification-test",
            state.clone(),
            Duration::from_secs(8),
        )?;
        let clsid = activator_id(&sender_identity(&crate::session::current().data_dir, true));
        let callback: INotificationActivationCallback =
            unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }
                .map_err(|e| format!("test native toast activator: {e}"))?;
        unsafe { callback.Activate(&desktop.app_id, windows::core::w!("open"), &[]) }
            .map_err(|e| format!("test toast activation: {e}"))?;
        if !state.show_window.swap(false, Ordering::Relaxed) {
            return Err("Native toast activation did not reach the app".into());
        }
        println!("Native COM toast activation reached the app.");
        println!("Windows presentation state: {:?}", unsafe {
            windows::Win32::UI::Shell::SHQueryUserNotificationState()
        });
        println!(
            "Toast popup suppressed: {:?}; priority: {:?}",
            desktop.current.as_ref().unwrap().0.SuppressPopup(),
            desktop.current.as_ref().unwrap().0.Priority()
        );
        println!(
            "Windows accepted the sample QR notification. It will be removed after 8 seconds."
        );
        std::thread::sleep(Duration::from_secs(2));
        if state
            .view
            .lock()
            .unwrap()
            .notification_message
            .starts_with("Windows rejected")
        {
            return Err("Windows rejected the sample QR notification".into());
        }
        if let Ok(history) = ToastNotificationManager::History() {
            let count = history
                .GetHistoryWithId(&desktop.app_id)
                .and_then(|list| list.Size())
                .map_err(|e| e.to_string())?;
            println!("Notifications recorded for this app: {count}");
        }
        std::thread::sleep(Duration::from_secs(6));
        Ok(())
    })();
    unsafe {
        RoUninitialize();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_toast_request_waits_for_qr_then_supports_resend_in_both_modes() {
        for tool_mode in [false, true] {
            let state = State::new();
            let mut view = state.view.lock().unwrap();
            view.tool2phone_active = tool_mode;
            view.url = "http://test.local:8080/".into();
            let now = Instant::now();
            view.tool2phone_popup_until = Some(now + crate::tool2phone::POPUP_TIME);
            assert!(notification_request(&mut view, false, now).is_none());
            view.qr = Some(qrcode::QrCode::new(view.url.as_bytes()).unwrap());
            assert!(notification_request(&mut view, true, now + Duration::from_secs(1)).is_none());
            assert_eq!(
                notification_request(&mut view, false, now + Duration::from_secs(1))
                    .unwrap()
                    .1,
                view.url
            );
            assert!(
                notification_request(&mut view, false, now + Duration::from_secs(46)).is_none()
            );
            view.tool2phone_popup_until = Some(now + Duration::from_secs(90));
            assert!(
                notification_request(&mut view, false, now + Duration::from_secs(46)).is_some()
            );
        }
    }
    #[test]
    fn test_notifications_have_a_separate_sender_from_real_shares() {
        let profile = Path::new("profile");
        assert_ne!(
            sender_identity(profile, false),
            sender_identity(profile, true)
        );
        assert_ne!(
            sender_identity(profile, false),
            sender_identity(Path::new("other-profile"), false)
        );
        assert_eq!(
            sender_identity(profile, false),
            sender_identity(profile, false)
        );
    }
    #[test]
    fn notification_contains_uncropped_qr_and_escapes_its_image_uri() {
        let xml = content("file:///C:/a&b/qr.png");
        assert!(xml.contains("a&amp;b"));
        assert!(xml.contains("hint-crop=\"none\""));
        assert!(!xml.contains("placement=\"hero\""));
        assert!(xml.contains("duration=\"long\""));
    }
    #[test]
    fn notification_image_is_a_complete_square_with_a_white_quiet_zone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("qr.png");
        write_qr("http://snip2phone.local:8080/", &path).unwrap();
        let image = image::open(path).unwrap().to_luma8();
        assert_eq!(image.width(), image.height());
        assert!(image.width() >= 384);
        for x in 0..image.width() {
            assert_eq!(image.get_pixel(x, 0).0, [255]);
        }
    }
}
