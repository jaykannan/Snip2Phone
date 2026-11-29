//! Observe the Windows snipping shortcut without consuming it. Clipboard contents
//! are read only after that shortcut, for at most CAPTURE_WAIT, once per snip.
use crate::ui::State;
use std::{
    io::Cursor,
    sync::{Arc, atomic::Ordering, mpsc::Sender},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{
            DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Threading::CreateMutexW,
        },
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

pub(crate) const CAPTURE_WAIT: Duration = Duration::from_secs(30);
pub(crate) const POPUP_TIME: Duration = Duration::from_secs(45);
const MAX_IMAGE: usize = 64 * 1024 * 1024;

pub(crate) fn popup_visible(active: bool, until: &mut Option<Instant>, now: Instant) -> bool {
    if until.is_some_and(|deadline| deadline <= now) {
        *until = None;
    }
    active && until.is_some()
}

#[derive(Default)]
struct Gate {
    armed: Option<(Instant, u32)>,
}
impl Gate {
    fn arm(&mut self, now: Instant, sequence: u32) {
        self.armed = Some((now, sequence));
    }
    fn accepts(&mut self, now: Instant, sequence: u32) -> bool {
        if self
            .armed
            .is_some_and(|(at, _)| now.duration_since(at) >= CAPTURE_WAIT)
        {
            self.armed = None;
        }
        self.armed.is_some_and(|(_, baseline)| sequence != baseline)
    }
}
#[derive(Debug, PartialEq)]
enum ShortcutEvent {
    Arm,
    Cancel,
}

#[derive(Default)]
struct ShortcutKeys {
    chord_down: bool,
    escape_down: bool,
}
#[derive(Default)]
struct ShortcutSnapshot {
    win: bool,
    shift: bool,
    s: bool,
    control: bool,
    alt: bool,
    escape: bool,
}
fn sample_keys(held: impl Fn(u16) -> bool) -> ShortcutSnapshot {
    ShortcutSnapshot {
        win: held(VK_LWIN.0) || held(VK_RWIN.0),
        shift: held(VK_LSHIFT.0) || held(VK_RSHIFT.0),
        s: held(b'S' as u16),
        control: held(VK_LCONTROL.0) || held(VK_RCONTROL.0),
        alt: held(VK_LMENU.0) || held(VK_RMENU.0),
        escape: held(VK_ESCAPE.0),
    }
}
impl ShortcutKeys {
    fn observe(&mut self, keys: ShortcutSnapshot) -> Option<ShortcutEvent> {
        let chord = keys.win && keys.shift && keys.s && !keys.control && !keys.alt;
        let arm = chord && !self.chord_down;
        let cancel = keys.escape && !self.escape_down;
        self.chord_down = chord;
        self.escape_down = keys.escape;
        if cancel {
            Some(ShortcutEvent::Cancel)
        } else if arm {
            Some(ShortcutEvent::Arm)
        } else {
            None
        }
    }
}

pub(crate) fn allowed() -> bool {
    let session = crate::session::current();
    if std::env::args().any(|arg| arg == "--enable-tool2phone") {
        return true;
    }
    session.kind == crate::session::Kind::Installed
        || (session.kind == crate::session::Kind::Portable && session.startup_allowed)
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // The timer retries clipboard contention/delayed rendering within the armed
    // window; notifications themselves never read or publish clipboard data.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn dib_to_bmp(dib: &[u8]) -> Result<Vec<u8>, String> {
    let fail = || "Unsupported clipboard bitmap".to_string();
    let u32_at = |at| {
        dib.get(at..at + 4)
            .and_then(|b| <[u8; 4]>::try_from(b).ok())
            .map(u32::from_le_bytes)
            .ok_or_else(fail)
    };
    let header = u32_at(0)? as usize;
    if !matches!(header, 40 | 108 | 124) || dib.len() < header || dib.len() > MAX_IMAGE {
        return Err(fail());
    }
    let bits = u16::from_le_bytes(dib[14..16].try_into().unwrap());
    if !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32) {
        return Err(fail());
    }
    let compression = u32_at(16)?;
    if !matches!(compression, 0 | 3) {
        return Err(fail());
    }
    let colors = u32_at(32)? as usize;
    let colors = if colors == 0 && bits <= 8 {
        1usize << bits
    } else {
        colors
    };
    let masks = if header == 40 && compression == 3 {
        12
    } else {
        0
    };
    let offset = header
        .checked_add(masks)
        .and_then(|n| n.checked_add(colors.checked_mul(4)?))
        .ok_or_else(fail)?;
    if offset >= dib.len() {
        return Err(fail());
    }
    let mut bmp = Vec::with_capacity(dib.len() + 14);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((dib.len() + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&((offset + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    Ok(bmp)
}

fn normalize(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?;
    let mut output = Cursor::new(Vec::new());
    image
        .write_to(&mut output, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    if output.get_ref().len() > MAX_IMAGE {
        return Err("Clipboard image is too large".into());
    }
    Ok(output.into_inner())
}

fn clipboard_image(window: HWND) -> Result<Option<Vec<u8>>, String> {
    unsafe {
        OpenClipboard(Some(window)).map_err(|e| e.to_string())?;
        struct Clipboard;
        impl Drop for Clipboard {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseClipboard();
                }
            }
        }
        let _clipboard = Clipboard;
        let png = RegisterClipboardFormatW(w!("PNG"));
        for format in [png, 17, 8] {
            // PNG, CF_DIBV5, CF_DIB
            if format == 0 || IsClipboardFormatAvailable(format).is_err() {
                continue;
            }
            let handle = GetClipboardData(format).map_err(|e| e.to_string())?;
            let global = HGLOBAL(handle.0);
            let size = GlobalSize(global);
            if size == 0 || size > MAX_IMAGE {
                return Err("Clipboard image exceeds the 64 MiB limit".into());
            }
            let data = GlobalLock(global);
            if data.is_null() {
                return Err("Clipboard image is not available yet".into());
            }
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), size).to_vec();
            let _ = GlobalUnlock(global);
            return if format == png {
                Ok(Some(bytes))
            } else {
                dib_to_bmp(&bytes).map(Some)
            };
        }
        Ok(None)
    }
}

fn enqueue(state: &State, capture: &Sender<()>, bytes: Vec<u8>, generation: u64) {
    let mut view = state.view.lock().unwrap();
    if !state.tool2phone_enabled.load(Ordering::Relaxed)
        || state.tool2phone_generation.load(Ordering::Relaxed) != generation
        || view.finished
        || view.recording_hotkey
        || (view.busy && !view.tool2phone_active)
    {
        return;
    }
    let mut pending = state.tool2phone_image.lock().unwrap();
    let notify = pending.is_none();
    *pending = Some(bytes);
    if view.tool2phone_active {
        state.stop.store(true, Ordering::Relaxed);
    }
    view.busy = true;
    if notify && capture.send(()).is_err() {
        *pending = None;
        view.busy = false;
    }
}

pub(crate) fn start(state: Arc<State>, capture: Sender<()>) {
    if !allowed() {
        state.log("Tool2Phone listener is off in this isolated session. --enable-tool2phone explicitly opts in.");
        return;
    }
    std::thread::spawn(move || {
        if let Err(error) = run(state.clone(), capture) {
            state.view.lock().unwrap().tool2phone_message =
                format!("Tool2Phone unavailable: {error}");
            state.log(format!("Tool2Phone unavailable: {error}"));
        }
    });
}

fn run(state: Arc<State>, capture: Sender<()>) -> Result<(), String> {
    unsafe {
        // Only one copy on this Windows login session may observe snips.
        let mutex = CreateMutexW(None, false, w!("Local\\Snip2Phone.Tool2Phone.Listener"))
            .map_err(|e| e.to_string())?;
        let already_exists = GetLastError() == ERROR_ALREADY_EXISTS;
        struct MutexHandle(HANDLE);
        impl Drop for MutexHandle {
            fn drop(&mut self) {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
        let _mutex = MutexHandle(mutex);
        if already_exists {
            return Err("another Snip2Phone session owns the snipping listener".into());
        }
        let instance = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        let class = w!("Snip2PhoneTool2PhoneListener");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let result = (|| {
            AddClipboardFormatListener(window).map_err(|e| e.to_string())?;
            // Read a few fixed key states without registering, hooking or
            // consuming keyboard input. This also works when Raw Input misses
            // the system chord or its modifier events.
            let mut keys = ShortcutKeys::default();
            let mut gate = Gate::default();
            let mut armed_generation = 0;
            // Keep image decoding off the input/clipboard notification message loop.
            let generation = state.tool2phone_generation.clone();
            let decode_generation = generation.clone();
            let decode_state = state.clone();
            let (decode_tx, decode_rx) = std::sync::mpsc::sync_channel::<(Vec<u8>, u64)>(1);
            std::thread::spawn(move || {
                while let Ok((bytes, token)) = decode_rx.recv() {
                    match normalize(bytes) {
                        Ok(png) if decode_generation.load(Ordering::Relaxed) == token => {
                            decode_state
                                .log("Tool2Phone matched Win+Shift+S with a new clipboard image.");
                            enqueue(&decode_state, &capture, png, token);
                        }
                        Ok(_) => {}
                        Err(error) => {
                            decode_state.view.lock().unwrap().tool2phone_message =
                                format!("Could not read snip: {error}");
                            decode_state.log(format!(
                                "Tool2Phone could not decode the clipboard image: {error}"
                            ));
                        }
                    }
                }
            });
            let timer = SetTimer(Some(window), 1, 10, None);
            if timer == 0 {
                return Err("could not start clipboard retry timer".into());
            }
            state.log("Tool2Phone ready: enable it in settings, then Win+Shift+S followed by a clipboard image within 30 seconds.");
            state.view.lock().unwrap().tool2phone_message =
                "Ready for Win+Shift+S when enabled.".into();
            state.tool2phone_listening.store(true, Ordering::Relaxed);
            let mut message = MSG::default();
            let mut next_clipboard_attempt = Instant::now();
            let mut clipboard_error: Option<String> = None;
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                if state.closed.load(Ordering::Relaxed) {
                    break;
                }
                if message.message == WM_TIMER || message.message == WM_CLIPBOARDUPDATE {
                    let now = Instant::now();
                    let action = keys.observe(sample_keys(|key| GetAsyncKeyState(key as i32) < 0));
                    match action {
                        Some(ShortcutEvent::Arm)
                            if state.tool2phone_enabled.load(Ordering::Relaxed) =>
                        {
                            armed_generation =
                                generation.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
                            gate.arm(now, GetClipboardSequenceNumber());
                            clipboard_error = None;
                            next_clipboard_attempt = now;
                            {
                                let mut view = state.view.lock().unwrap();
                                view.tool2phone_shortcut_at = Some(now);
                                view.tool2phone_shortcut_count =
                                    view.tool2phone_shortcut_count.saturating_add(1);
                                view.tool2phone_message = "Win+Shift+S detected. Waiting up to 30 seconds for a new clipboard image.".into();
                            }
                            state.log("Tool2Phone detected Win+Shift+S; waiting for a new clipboard image.");
                        }
                        Some(ShortcutEvent::Cancel) if gate.armed.is_some() => {
                            gate.armed = None;
                            generation.fetch_add(1, Ordering::Relaxed);
                            state.view.lock().unwrap().tool2phone_message =
                                "Snip cancelled. Press Win+Shift+S to try again.".into();
                            state.log("Tool2Phone pending snip cancelled with Escape.");
                        }
                        _ => {}
                    }
                    if !state.tool2phone_enabled.load(Ordering::Relaxed)
                        || armed_generation != generation.load(Ordering::Relaxed)
                    {
                        gate.armed = None;
                    }
                    let sequence = GetClipboardSequenceNumber();
                    let token = generation.load(Ordering::Relaxed);
                    let was_waiting = gate.armed.is_some();
                    let armed = gate.accepts(now, sequence);
                    state
                        .tool2phone_waiting
                        .store(gate.armed.is_some(), Ordering::Relaxed);
                    if was_waiting && gate.armed.is_none() {
                        let reason = clipboard_error
                            .as_deref()
                            .unwrap_or("No new clipboard image arrived");
                        let message =
                            format!("{reason} within 30 seconds. Press Win+Shift+S to try again.");
                        state.view.lock().unwrap().tool2phone_message = message.clone();
                        state.log(format!("Tool2Phone: {message}"));
                    }
                    if armed
                        && (now >= next_clipboard_attempt || message.message == WM_CLIPBOARDUPDATE)
                    {
                        next_clipboard_attempt = now + Duration::from_millis(75);
                        match clipboard_image(window) {
                            Ok(Some(bytes))
                                if GetClipboardSequenceNumber() == sequence
                                    && generation.load(Ordering::Relaxed) == token
                                    && gate.accepts(Instant::now(), sequence) =>
                            {
                                gate.armed = None;
                                state.tool2phone_waiting.store(false, Ordering::Relaxed);
                                state.view.lock().unwrap().tool2phone_message =
                                    "Clipboard image received. Preparing your QR code…".into();
                                state
                                    .log("Tool2Phone received a new clipboard image; decoding it.");
                                if decode_tx.try_send((bytes, token)).is_err() {
                                    state.view.lock().unwrap().tool2phone_message =
                                        "Still processing the previous snip. Please try again."
                                            .into();
                                    state.log("Tool2Phone is still decoding the previous snip; this snip was skipped.");
                                }
                            }
                            Err(error) if clipboard_error.as_ref() != Some(&error) => {
                                state.log(format!(
                                    "Tool2Phone clipboard not ready; retrying: {error}"
                                ));
                                clipboard_error = Some(error);
                            }
                            _ => {}
                        }
                    }
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let _ = KillTimer(Some(window), timer);
            generation.fetch_add(1, Ordering::Relaxed);
            state.tool2phone_listening.store(false, Ordering::Relaxed);
            state.tool2phone_waiting.store(false, Ordering::Relaxed);
            Ok(())
        })();
        let _ = RemoveClipboardFormatListener(window);
        let _ = DestroyWindow(window);
        let _ = UnregisterClassW(class, Some(instance.into()));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn passive_sampler_detects_both_sides_and_requires_the_complete_chord() {
        for (win, shift) in [(VK_LWIN.0, VK_LSHIFT.0), (VK_RWIN.0, VK_RSHIFT.0)] {
            let held = [win, shift, b'S' as u16];
            let mut keys = ShortcutKeys::default();
            assert_eq!(
                keys.observe(sample_keys(|key| held.contains(&key))),
                Some(ShortcutEvent::Arm)
            );
            assert_eq!(keys.observe(sample_keys(|key| held.contains(&key))), None);
            keys.observe(ShortcutSnapshot::default());
            for extra in [VK_LCONTROL.0, VK_RCONTROL.0, VK_LMENU.0, VK_RMENU.0] {
                assert_eq!(
                    keys.observe(sample_keys(|key| held.contains(&key) || key == extra)),
                    None
                );
            }
            assert_eq!(
                keys.observe(sample_keys(|key| held.contains(&key))),
                Some(ShortcutEvent::Arm)
            );
            assert_eq!(
                keys.observe(sample_keys(|key| key == VK_ESCAPE.0)),
                Some(ShortcutEvent::Cancel)
            );
            assert_eq!(keys.observe(sample_keys(|key| key == VK_ESCAPE.0)), None);
            keys.observe(ShortcutSnapshot::default());
            assert_eq!(
                keys.observe(sample_keys(|key| key == win || key == shift)),
                None
            );
            assert_eq!(keys.observe(sample_keys(|key| key == b'S' as u16)), None);
        }
    }

    #[test]
    fn needs_shortcut_then_new_clipboard_sequence_within_deadline() {
        let now = Instant::now();
        let mut gate = Gate::default();
        assert!(!gate.accepts(now, 2));
        gate.arm(now, 2);
        assert!(!gate.accepts(now + Duration::from_secs(1), 2));
        assert!(gate.accepts(now + Duration::from_secs(29), 3));
        assert!(!gate.accepts(now + CAPTURE_WAIT, 3));
        assert!(!gate.accepts(now + CAPTURE_WAIT, 4));
        gate.arm(now, u32::MAX);
        assert!(gate.accepts(now, 0)); // Windows sequence numbers wrap.
        gate.armed = None; // Escape / feature disabled / consumed image.
        assert!(!gate.accepts(now, 1));
    }
    #[test]
    fn clipboard_dib_decodes_and_malformed_headers_are_rejected() {
        let image = image::RgbImage::from_pixel(2, 2, image::Rgb([12, 180, 99]));
        let mut bmp = Cursor::new(Vec::new());
        image.write_to(&mut bmp, image::ImageFormat::Bmp).unwrap();
        let bytes = bmp.into_inner();
        let rebuilt = dib_to_bmp(&bytes[14..]).unwrap();
        let png = normalize(rebuilt).unwrap();
        assert_eq!(image::load_from_memory(&png).unwrap().to_rgb8(), image);
        for length in 0..40 {
            assert!(dib_to_bmp(&vec![0; length]).is_err());
        }
        let mut malformed = bytes[14..].to_vec();
        malformed[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dib_to_bmp(&malformed).is_err());
    }

    #[test]
    fn popup_expires_without_stopping_the_share() {
        let now = Instant::now();
        let mut until = Some(now + POPUP_TIME);
        assert!(popup_visible(true, &mut until, now));
        assert!(!popup_visible(false, &mut until, now));
        assert!(!popup_visible(true, &mut until, now + POPUP_TIME));
        assert!(until.is_none());
        assert!(!popup_visible(true, &mut until, now));
    }

    #[test]
    fn new_snips_replace_tool_shares_but_never_regular_captures() {
        let state = State::new();
        state.tool2phone_enabled.store(true, Ordering::Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        state.view.lock().unwrap().busy = true;
        enqueue(&state, &tx, vec![1], 0);
        assert!(state.tool2phone_image.lock().unwrap().is_none());
        assert!(rx.try_recv().is_err());
        state.view.lock().unwrap().busy = false;
        enqueue(&state, &tx, vec![2], 0);
        assert!(state.view.lock().unwrap().busy);
        assert!(!state.stop.load(Ordering::Relaxed));
        state.view.lock().unwrap().tool2phone_active = true;
        enqueue(&state, &tx, vec![3], 0);
        assert!(state.stop.load(Ordering::Relaxed));
        assert_eq!(state.tool2phone_image.lock().unwrap().take(), Some(vec![3]));
        assert!(rx.try_recv().is_ok());
        assert!(
            rx.try_recv().is_err(),
            "coalesce pending images without extra native-capture events"
        );
        state.tool2phone_enabled.store(false, Ordering::Relaxed);
        enqueue(&state, &tx, vec![4], 0);
        assert!(state.tool2phone_image.lock().unwrap().is_none());
        state.tool2phone_enabled.store(true, Ordering::Relaxed);
        state.tool2phone_generation.fetch_add(1, Ordering::Relaxed);
        enqueue(&state, &tx, vec![5], 0);
        assert!(
            state.tool2phone_image.lock().unwrap().is_none(),
            "a stale decode cannot survive a mode switch"
        );
    }
}
