use crate::ui::State;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashSet,
    io::Write,
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc::Sender},
};
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Hotkey {
    modifiers: u32,
    key: u32,
    key_name: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self::for_development(cfg!(debug_assertions))
    }
}

impl Hotkey {
    fn for_development(development: bool) -> Self {
        Self {
            modifiers: MOD_CONTROL.0 | if development { MOD_SHIFT.0 } else { MOD_ALT.0 },
            key: VK_SNAPSHOT.0 as u32,
            key_name: "Print Screen".into(),
        }
    }
    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        for (flag, name) in [
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
            (MOD_WIN, "Win/Super"),
        ] {
            if self.modifiers & flag.0 != 0 {
                parts.push(name.to_string());
            }
        }
        parts.push(self.key_name.clone());
        parts.join(" + ")
    }
    fn register(&self, id: i32) -> windows::core::Result<()> {
        if self.windows_snipping_shortcut() {
            return Err(windows::core::Error::new(
                E_INVALIDARG,
                "Win+Shift+S belongs to Windows Snipping Tool. Choose another capture shortcut.",
            ));
        }
        unsafe {
            RegisterHotKey(
                None,
                id,
                HOT_KEY_MODIFIERS(self.modifiers) | MOD_NOREPEAT,
                self.key,
            )
        }
    }
    fn windows_snipping_shortcut(&self) -> bool {
        self.key == b'S' as u32 && self.modifiers == (MOD_WIN.0 | MOD_SHIFT.0)
    }
}

fn settings_path() -> Result<PathBuf, String> {
    Ok(crate::session::current().data_dir.join("hotkey.json"))
}

pub(crate) fn load() -> Result<Hotkey, String> {
    load_from(settings_path()?)
}

fn load_from(path: PathBuf) -> Result<Hotkey, String> {
    let contents = match std::fs::read(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Hotkey::default()),
        Err(error) => return Err(error.to_string()),
    };
    let hotkey: Hotkey = serde_json::from_slice(&contents).map_err(|error| error.to_string())?;
    let supported = MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0 | MOD_WIN.0;
    if hotkey.windows_snipping_shortcut() {
        return Err("Win+Shift+S is reserved for Windows Snipping Tool; using the default capture shortcut.".into());
    }
    if !(1..=254).contains(&hotkey.key)
        || is_modifier(hotkey.key)
        || hotkey.modifiers & !supported != 0
        || hotkey.key_name.is_empty()
    {
        return Err("Saved hotkey is invalid".into());
    }
    Ok(hotkey)
}

fn save(hotkey: &Hotkey) -> Result<(), String> {
    save_to(hotkey, settings_path()?)
}

fn save_to(hotkey: &Hotkey, path: PathBuf) -> Result<(), String> {
    let directory = path.parent().ok_or("No settings directory")?;
    std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(hotkey).map_err(|error| error.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

fn is_modifier(key: u32) -> bool {
    matches!(key, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5)
}

#[derive(Default)]
struct Recorder {
    state: Option<Arc<State>>,
    pressed: HashSet<u32>,
    ignore_until_release: bool,
}
thread_local! { static RECORDER: RefCell<Recorder> = RefCell::new(Recorder::default()); }

unsafe extern "system" fn record_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(None, code, message, data) };
    }
    let down = matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let up = matches!(message.0 as u32, WM_KEYUP | WM_SYSKEYUP);
    if !down && !up {
        return unsafe { CallNextHookEx(None, code, message, data) };
    }
    // Windows supplies this structure for the duration of a low-level hook call.
    let event = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
    let consumed = RECORDER.with(|recorder| {
        let mut recorder = recorder.borrow_mut();
        let Some(state) = recorder.state.clone() else {
            return false;
        };
        let mut view = state.view.lock().unwrap();
        if !view.recording_hotkey {
            return false;
        }
        if down {
            let fresh = recorder.pressed.insert(event.vkCode);
            if fresh
                && !recorder.ignore_until_release
                && !is_modifier(event.vkCode)
                && view.hotkey_candidate.is_none()
            {
                let mut modifiers = 0;
                for (keys, flag) in [
                    (&[0x11, 0xa2, 0xa3][..], MOD_CONTROL),
                    (&[0x12, 0xa4, 0xa5][..], MOD_ALT),
                    (&[0x10, 0xa0, 0xa1][..], MOD_SHIFT),
                    (&[0x5b, 0x5c][..], MOD_WIN),
                ] {
                    if keys.iter().any(|key| recorder.pressed.contains(key)) {
                        modifiers |= flag.0;
                    }
                }
                if event.vkCode == VK_ESCAPE.0 as u32 && modifiers == 0 {
                    view.recording_hotkey = false;
                    view.hotkey_message = "Shortcut change cancelled.".into();
                } else {
                    let mut text = [0u16; 80];
                    let scan_code = if event.scanCode == 0 {
                        // Injected key events can omit the hardware scan code.
                        unsafe { MapVirtualKeyW(event.vkCode, MAPVK_VK_TO_VSC) }
                    } else {
                        event.scanCode
                    };
                    let scan = (scan_code << 16) | ((event.flags.0 & LLKHF_EXTENDED.0) << 24);
                    let length = unsafe { GetKeyNameTextW(scan as i32, &mut text) };
                    let key_name = if length > 0 {
                        String::from_utf16_lossy(&text[..length as usize])
                    } else {
                        format!("Key 0x{:02X}", event.vkCode)
                    };
                    let hotkey = Hotkey {
                        modifiers,
                        key: event.vkCode,
                        key_name,
                    };
                    view.hotkey_message = format!("Release keys to use {}", hotkey.label());
                    view.hotkey_candidate = Some(hotkey);
                }
            }
        } else {
            recorder.pressed.remove(&event.vkCode);
            if recorder.pressed.is_empty() {
                recorder.ignore_until_release = false;
            }
            if recorder.pressed.is_empty() && view.hotkey_candidate.is_some() {
                view.pending_hotkey = view.hotkey_candidate.take();
                view.recording_hotkey = false;
                view.hotkey_message = "Applying shortcut…".into();
            }
        }
        true
    });
    if consumed {
        LRESULT(1)
    } else {
        unsafe { CallNextHookEx(None, code, message, data) }
    }
}

fn message(state: &State, text: String) {
    {
        let mut view = state.view.lock().unwrap();
        view.hotkey_message = text.clone();
        if !view.busy && view.status.starts_with("Ready.") {
            view.status = format!("Ready. Press {} or Capture.", view.hotkey.label());
        }
    }
    state.log(text);
}

pub(crate) fn run(capture: Sender<()>, state: Arc<State>) {
    let mut binding = state.view.lock().unwrap().hotkey.clone();
    let mut tool_mode = state.tool2phone_enabled.load(Ordering::Relaxed);
    let mut active = if tool_mode {
        message(
            &state,
            "Capture shortcut paused in Tool2Phone mode. Windows owns Win+Shift+S.".into(),
        );
        None
    } else {
        match binding.register(1) {
            Ok(()) => {
                message(&state, format!("Shortcut ready: {}", binding.label()));
                Some(1)
            }
            Err(error) => {
                message(
                    &state,
                    format!("Shortcut unavailable: {error}. Choose Change hotkey."),
                );
                None
            }
        }
    };
    let mut hook: Option<HHOOK> = None;
    RECORDER.with(|recorder| recorder.borrow_mut().state = Some(state.clone()));
    let timer = unsafe { SetTimer(None, 1, 75, None) };
    if timer == 0 {
        message(
            &state,
            "Could not start the shortcut settings listener.".into(),
        );
        if let Some(id) = active {
            unsafe {
                let _ = UnregisterHotKey(None, id);
            }
        }
        RECORDER.with(|recorder| *recorder.borrow_mut() = Recorder::default());
        return;
    }
    let mut event = MSG::default();
    while !state.closed.load(Ordering::Relaxed) {
        let result = unsafe { GetMessageW(&mut event, None, 0, 0) }.0;
        if result <= 0 {
            if result == -1 {
                message(
                    &state,
                    format!(
                        "Shortcut listener stopped: {}",
                        windows::core::Error::from_thread()
                    ),
                );
            }
            break;
        }
        if event.message == WM_HOTKEY && active == Some(event.wParam.0 as i32) {
            state.request_capture(&capture, crate::screen_capture::cursor_position());
        }
        if event.message == WM_TIMER {
            let next_mode = state.tool2phone_enabled.load(Ordering::Relaxed);
            if next_mode != tool_mode {
                tool_mode = next_mode;
                if tool_mode {
                    if let Some(id) = active.take() {
                        unsafe {
                            let _ = UnregisterHotKey(None, id);
                        }
                    }
                    message(
                        &state,
                        "Capture shortcut paused in Tool2Phone mode. Windows owns Win+Shift+S."
                            .into(),
                    );
                } else {
                    match binding.register(1) {
                        Ok(()) => {
                            active = Some(1);
                            message(&state, format!("Shortcut ready: {}", binding.label()));
                        }
                        Err(error) => message(
                            &state,
                            format!(
                                "Could not restore capture shortcut: {error}. Choose Change hotkey or Capture."
                            ),
                        ),
                    }
                }
            }
            let recording = !tool_mode && state.view.lock().unwrap().recording_hotkey;
            if recording && hook.is_none() {
                RECORDER.with(|recorder| {
                    let mut recorder = recorder.borrow_mut();
                    recorder.pressed.clear();
                    // Exclude mouse buttons. Ignore a held Enter/Space that
                    // activated Change hotkey until that key is released.
                    for key in 8..=254 {
                        if !matches!(key, 0x10..=0x12)
                            && unsafe { GetAsyncKeyState(key as i32) } < 0
                        {
                            recorder.pressed.insert(key);
                        }
                    }
                    recorder.ignore_until_release =
                        recorder.pressed.iter().any(|key| !is_modifier(*key));
                });
                let installed = unsafe {
                    GetModuleHandleW(None).and_then(|instance| {
                        SetWindowsHookExW(
                            WH_KEYBOARD_LL,
                            Some(record_key),
                            Some(instance.into()),
                            0,
                        )
                    })
                };
                match installed {
                    Ok(installed) => {
                        hook = Some(installed);
                        state.view.lock().unwrap().hotkey_message =
                            "Press a new shortcut. Win/Super is supported. Esc cancels.".into();
                    }
                    Err(error) => {
                        state.view.lock().unwrap().recording_hotkey = false;
                        message(&state, format!("Could not record shortcut: {error}"));
                    }
                }
            } else if !recording && let Some(installed) = hook.take() {
                unsafe {
                    let _ = UnhookWindowsHookEx(installed);
                }
            }
            let pending = if tool_mode {
                None
            } else {
                state.view.lock().unwrap().pending_hotkey.take()
            };
            if let Some(next) = pending {
                if active.is_some()
                    && next.modifiers == binding.modifiers
                    && next.key == binding.key
                {
                    message(&state, "Shortcut unchanged.".into());
                    continue;
                }
                let next_id = if active == Some(1) { 2 } else { 1 };
                match next.register(next_id) {
                    Ok(()) => {
                        if let Some(id) = active {
                            unsafe {
                                let _ = UnregisterHotKey(None, id);
                            }
                        }
                        active = Some(next_id);
                        binding = next;
                        state.view.lock().unwrap().hotkey = binding.clone();
                        match save(&binding) {
                            Ok(()) => {
                                message(&state, format!("Shortcut saved: {}", binding.label()))
                            }
                            Err(error) => message(
                                &state,
                                format!(
                                    "Shortcut active for this session; could not save: {error}"
                                ),
                            ),
                        }
                    }
                    Err(error) => message(
                        &state,
                        format!(
                            "Shortcut reserved or already in use: {error}. {}",
                            if active.is_some() {
                                "Previous shortcut retained."
                            } else {
                                "Choose another shortcut or use Capture."
                            }
                        ),
                    ),
                }
            }
        }
        unsafe {
            let _ = TranslateMessage(&event);
            DispatchMessageW(&event);
        }
    }
    if let Some(installed) = hook {
        unsafe {
            let _ = UnhookWindowsHookEx(installed);
        }
    }
    if let Some(id) = active {
        unsafe {
            let _ = UnregisterHotKey(None, id);
        }
    }
    unsafe {
        let _ = KillTimer(None, timer);
    }
    RECORDER.with(|recorder| *recorder.borrow_mut() = Recorder::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_snipping_shortcut_cannot_be_registered_or_loaded_as_native_capture() {
        let binding = Hotkey {
            modifiers: MOD_WIN.0 | MOD_SHIFT.0,
            key: b'S' as u32,
            key_name: "S".into(),
        };
        assert_eq!(binding.register(103).unwrap_err().code(), E_INVALIDARG);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("hotkey.json");
        save_to(&binding, path.clone()).unwrap();
        assert!(
            load_from(path)
                .err()
                .expect("Windows' snipping shortcut must be rejected")
                .contains("reserved for Windows Snipping Tool")
        );
    }

    #[test]
    fn debug_and_release_default_shortcuts_are_distinct() {
        let debug = Hotkey::for_development(true);
        let release = Hotkey::for_development(false);
        assert_eq!(debug.label(), "Ctrl + Shift + Print Screen");
        assert_eq!(release.label(), "Ctrl + Alt + Print Screen");
        assert_ne!(debug.modifiers, release.modifiers);
        assert_eq!(debug.key, release.key);
        assert_eq!(
            Hotkey::default().modifiers,
            if cfg!(debug_assertions) {
                debug.modifiers
            } else {
                release.modifiers
            }
        );
    }

    fn recorder() -> Arc<State> {
        let state = State::new();
        {
            let mut view = state.view.lock().unwrap();
            view.hotkey = Hotkey::default();
            view.recording_hotkey = true;
        }
        RECORDER.with(|recorder| {
            *recorder.borrow_mut() = Recorder {
                state: Some(state.clone()),
                ..Default::default()
            }
        });
        state
    }

    fn event(key: u32, down: bool) {
        let event = KBDLLHOOKSTRUCT {
            vkCode: key,
            ..Default::default()
        };
        let result = unsafe {
            record_key(
                0,
                WPARAM(if down { WM_KEYDOWN } else { WM_KEYUP } as usize),
                LPARAM(&event as *const _ as isize),
            )
        };
        assert_eq!(result.0, 1);
    }

    #[test]
    fn windows_modifier_is_recorded_and_applied_only_after_all_keys_are_released() {
        let state = recorder();
        for key in [0xa2, 0xa1, 0x5c, VK_F9.0 as u32] {
            event(key, true);
        }
        event(VK_F9.0 as u32, false);
        assert!(state.view.lock().unwrap().pending_hotkey.is_none());
        for key in [0x5c, 0xa1, 0xa2] {
            event(key, false);
        }
        let view = state.view.lock().unwrap();
        assert!(!view.recording_hotkey);
        let hotkey = view.pending_hotkey.as_ref().unwrap();
        assert_eq!(hotkey.modifiers, MOD_CONTROL.0 | MOD_SHIFT.0 | MOD_WIN.0);
        assert_eq!(hotkey.key, VK_F9.0 as u32);
        assert_eq!(hotkey.key_name, "F9");
        assert!(hotkey.label().contains("Win/Super"));
    }

    #[test]
    fn escape_cancels_without_changing_the_existing_shortcut() {
        let state = recorder();
        event(VK_ESCAPE.0 as u32, true);
        let view = state.view.lock().unwrap();
        assert!(!view.recording_hotkey);
        assert!(view.pending_hotkey.is_none());
        assert_eq!(view.hotkey.key, VK_SNAPSHOT.0 as u32);
    }

    #[test]
    fn saved_shortcuts_round_trip_and_replace_existing_settings() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("hotkey.json");
        assert_eq!(load_from(path.clone()).unwrap().key, VK_SNAPSHOT.0 as u32);
        let mut binding = Hotkey {
            modifiers: MOD_WIN.0 | MOD_CONTROL.0,
            key: VK_F24.0 as u32,
            key_name: "F24".into(),
        };
        save_to(&binding, path.clone()).unwrap();
        let loaded = load_from(path.clone()).unwrap();
        assert_eq!(loaded.label(), binding.label());
        assert_eq!(loaded.key, binding.key);
        binding.modifiers = MOD_ALT.0 | MOD_SHIFT.0;
        binding.key = VK_F9.0 as u32;
        binding.key_name = "F9".into();
        save_to(&binding, path.clone()).unwrap();
        assert_eq!(load_from(path).unwrap().label(), binding.label());
    }

    #[test]
    fn malformed_and_modifier_only_settings_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("hotkey.json");
        std::fs::write(&path, b"{malformed").unwrap();
        assert!(load_from(path.clone()).is_err());
        save_to(
            &Hotkey {
                modifiers: MOD_CONTROL.0,
                key: VK_LWIN.0 as u32,
                key_name: "Win".into(),
            },
            path.clone(),
        )
        .unwrap();
        assert!(load_from(path).is_err());
    }

    #[test]
    fn windows_global_registration_accepts_super_and_rejects_conflicts() {
        struct Registration(i32);
        impl Drop for Registration {
            fn drop(&mut self) {
                unsafe {
                    let _ = UnregisterHotKey(None, self.0);
                }
            }
        }
        let binding = Hotkey {
            modifiers: MOD_WIN.0 | MOD_CONTROL.0 | MOD_SHIFT.0 | MOD_ALT.0,
            key: VK_F24.0 as u32,
            key_name: "F24".into(),
        };
        binding.register(101).unwrap();
        let registered = Registration(101);
        assert!(binding.register(102).is_err());
        drop(registered);
        binding.register(102).unwrap();
        let _registered = Registration(102);
    }
}
