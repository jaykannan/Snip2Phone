//! A native notification-area icon hosted by the GPUI thread's message loop.
use crate::ui::State;
use std::cell::Cell;
use std::sync::{Arc, atomic::Ordering, mpsc::Sender};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR, w},
};

const CALLBACK: u32 = WM_APP + 31;
const REQUEST_OPEN: u32 = WM_APP + 32;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: usize = 1;
const CAPTURE: usize = 2;
const STOP: usize = 3;
const QUIT: usize = 4;
const MODE_TIMER: usize = 1;

struct Context {
    state: Arc<State>,
    capture: Sender<()>,
    icons: [HICON; 2],
    displayed_tool_mode: Cell<bool>,
    taskbar_created: u32,
    retry_at: Cell<Option<Instant>>,
}

impl Context {
    fn data(&self, window: HWND) -> NOTIFYICONDATAW {
        let tool_mode = self.state.tool2phone_enabled.load(Ordering::Relaxed);
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: self.icons[usize::from(tool_mode)],
            ..Default::default()
        };
        let tip: Vec<_> = format!(
            "{} - {}",
            crate::session::current().label,
            if tool_mode {
                "Tool2Phone mode | Win+Shift+S"
            } else {
                "Snip2Phone mode | Capture to phone"
            }
        )
        .encode_utf16()
        .collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }
    fn add(&self, window: HWND) -> bool {
        let mut data = self.data(window);
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool()
            && !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
        {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
        self.displayed_tool_mode
            .set(self.state.tool2phone_enabled.load(Ordering::Relaxed));
        true
    }
    fn recovery_result(&self, available: bool) {
        self.state
            .tray_available
            .store(available, Ordering::Relaxed);
        self.retry_at
            .set((!available).then(|| Instant::now() + Duration::from_secs(1)));
        // Explorer can be unavailable briefly after resume. Recovery must never
        // promote a hidden app to the foreground; explicit Open still works.
    }
    fn refresh_mode(&self, window: HWND) {
        if let Some(at) = self.retry_at.get() {
            if Instant::now() >= at {
                let available = self.add(window);
                self.recovery_result(available);
                if available {
                    self.state
                        .log("Tray icon restored without opening the window.");
                }
            }
            return;
        }
        let tool_mode = self.state.tool2phone_enabled.load(Ordering::Relaxed);
        if tool_mode != self.displayed_tool_mode.get()
            && unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.data(window)) }.as_bool()
        {
            self.displayed_tool_mode.set(tool_mode);
        }
    }
    fn action(&self, command: usize) {
        match command {
            SHOW => self.state.show_window.store(true, Ordering::Relaxed),
            CAPTURE => self
                .state
                .request_capture(&self.capture, crate::screen_capture::cursor_position()),
            STOP => self.state.stop.store(true, Ordering::Relaxed),
            QUIT => self.state.closed.store(true, Ordering::Relaxed),
            _ => {}
        }
    }
    fn menu(&self, window: HWND) -> windows::core::Result<()> {
        unsafe {
            let menu = CreatePopupMenu()?;
            let result = (|| {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    SHOW,
                    &HSTRING::from(format!("Open {}", crate::session::current().label)),
                )?;
                let busy = self.state.view.lock().unwrap().busy;
                let tool_mode = self.state.tool2phone_enabled.load(Ordering::Relaxed);
                AppendMenuW(
                    menu,
                    MF_STRING
                        | if busy || tool_mode {
                            MF_GRAYED
                        } else {
                            MF_ENABLED
                        },
                    CAPTURE,
                    if tool_mode {
                        w!("Tool2Phone: use Win+Shift+S")
                    } else {
                        w!("Capture screenshot")
                    },
                )?;
                AppendMenuW(
                    menu,
                    MF_STRING | if busy { MF_ENABLED } else { MF_GRAYED },
                    STOP,
                    w!("Stop sharing"),
                )?;
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QUIT,
                    &HSTRING::from(format!("Quit {}", crate::session::current().label)),
                )?;
                SetMenuDefaultItem(menu, SHOW as u32, 0)?;
                let mut cursor = POINT::default();
                GetCursorPos(&mut cursor)?;
                let _ = SetForegroundWindow(window);
                let choice = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    cursor.x,
                    cursor.y,
                    None,
                    window,
                    None,
                )
                .0 as usize;
                let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
                self.action(choice);
                Ok(())
            })();
            let _ = DestroyMenu(menu);
            result
        }
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
    }
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Context;
    if !pointer.is_null() {
        // The boxed Context lives until after DestroyWindow completes in Tray::drop.
        let context = unsafe { &*pointer };
        if message == WM_TIMER && wparam.0 == MODE_TIMER {
            context.refresh_mode(window);
            return LRESULT(0);
        }
        if message == REQUEST_OPEN {
            context.action(SHOW);
            return LRESULT(0);
        }
        if message == CALLBACK {
            match lparam.0 as u32 & 0xffff {
                WM_LBUTTONUP | NIN_SELECT | KEY_SELECT => context.action(SHOW),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    if let Err(error) = context.menu(window) {
                        context
                            .state
                            .log(format!("Could not open tray menu: {error}"));
                    }
                }
                _ => {}
            }
            return LRESULT(0);
        }
        if message == context.taskbar_created && message != 0 {
            let available = context.add(window);
            context.recovery_result(available);
            if !available {
                context.state.log(
                    "Windows is rebuilding the notification area. Retrying the tray icon quietly.",
                );
            }
            return LRESULT(0);
        }
    }
    if message == WM_NCDESTROY {
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

pub(crate) struct Tray {
    window: HWND,
    context: Box<Context>,
}

impl Tray {
    pub fn new(state: Arc<State>, capture: Sender<()>) -> windows::core::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let load_icon = |resource| {
                LoadImageW(
                    Some(instance.into()),
                    PCWSTR(resource as _),
                    IMAGE_ICON,
                    0,
                    0,
                    LR_DEFAULTSIZE | LR_SHARED,
                )
                .map(|icon| HICON(icon.0))
            };
            let icons = [load_icon(1)?, load_icon(2)?];
            let initial_mode = state.tool2phone_enabled.load(Ordering::Relaxed);
            let mut context = Box::new(Context {
                state,
                capture,
                icons,
                displayed_tool_mode: Cell::new(initial_mode),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                retry_at: Cell::new(None),
            });
            let class_name = HSTRING::from(crate::session::current().tray_class.as_str());
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(windows::core::Error::from_thread());
            }
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class.lpszClassName,
                w!("Snip2Phone notification area"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                Some((&mut *context as *mut Context).cast()),
            )?;
            let tray = Self { window, context };
            if SetTimer(Some(window), MODE_TIMER, 150, None) == 0 {
                return Err(windows::core::Error::from_thread());
            }
            if !tray.context.add(window) {
                return Err(windows::core::Error::new(
                    E_FAIL,
                    "Windows could not add the notification-area icon",
                ));
            }
            tray.context
                .state
                .tray_available
                .store(true, Ordering::Relaxed);
            Ok(tray)
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.context
            .state
            .tray_available
            .store(false, Ordering::Relaxed);
        unsafe {
            let _ = KillTimer(Some(self.window), MODE_TIMER);
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.context.data(self.window));
            let _ = DestroyWindow(self.window);
        }
    }
}

/// Reuse a running tray app on subsequent launches instead of competing for its hotkey.
pub(crate) fn open_existing(show: bool) -> bool {
    unsafe {
        let Ok(window) = FindWindowW(
            &HSTRING::from(crate::session::current().tray_class.as_str()),
            PCWSTR::null(),
        ) else {
            return false;
        };
        !show || PostMessageW(Some(window), REQUEST_OPEN, WPARAM(0), LPARAM(0)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_actions_keep_show_stop_and_exit_distinct() {
        let state = State::new();
        let (capture, receiver) = std::sync::mpsc::channel();
        let context = Context {
            state: state.clone(),
            capture,
            icons: [HICON::default(); 2],
            displayed_tool_mode: Cell::new(false),
            taskbar_created: 0,
            retry_at: Cell::new(None),
        };
        context.recovery_result(false);
        assert!(context.retry_at.get().is_some());
        assert!(!state.show_window.load(Ordering::Relaxed));
        context.recovery_result(true);
        assert!(context.retry_at.get().is_none());
        assert!(state.tray_available.load(Ordering::Relaxed));
        assert!(!state.show_window.load(Ordering::Relaxed));
        context.action(SHOW);
        assert!(state.show_window.load(Ordering::Relaxed));
        assert!(!state.closed.load(Ordering::Relaxed));
        context.action(CAPTURE);
        assert!(receiver.try_recv().is_ok());
        assert!(state.view.lock().unwrap().busy);
        context.action(STOP);
        assert!(state.stop.load(Ordering::Relaxed));
        assert!(!state.closed.load(Ordering::Relaxed));
        context.action(QUIT);
        assert!(state.closed.load(Ordering::Relaxed));
    }
}
