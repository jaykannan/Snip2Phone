//! A native notification-area icon hosted by the GPUI thread's message loop.
use crate::ui::State;
use std::sync::{Arc, atomic::Ordering, mpsc::Sender};
use windows::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const CALLBACK: u32 = WM_APP + 31;
const REQUEST_OPEN: u32 = WM_APP + 32;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const SHOW: usize = 1;
const CAPTURE: usize = 2;
const STOP: usize = 3;
const QUIT: usize = 4;

struct Context {
    state: Arc<State>,
    capture: Sender<()>,
    icon: HICON,
    taskbar_created: u32,
}

impl Context {
    fn data(&self, window: HWND) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: CALLBACK,
            hIcon: self.icon,
            ..Default::default()
        };
        let tip: Vec<_> = "Snip2Phone - Capture and share to your phone"
            .encode_utf16()
            .collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        data
    }
    fn add(&self, window: HWND) -> bool {
        let mut data = self.data(window);
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
        true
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
                AppendMenuW(menu, MF_STRING, SHOW, w!("Open Snip2Phone"))?;
                let busy = self.state.view.lock().unwrap().busy;
                AppendMenuW(
                    menu,
                    MF_STRING | if busy { MF_GRAYED } else { MF_ENABLED },
                    CAPTURE,
                    w!("Capture screenshot"),
                )?;
                AppendMenuW(
                    menu,
                    MF_STRING | if busy { MF_ENABLED } else { MF_GRAYED },
                    STOP,
                    w!("Stop sharing"),
                )?;
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())?;
                AppendMenuW(menu, MF_STRING, QUIT, w!("Quit Snip2Phone"))?;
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
            context
                .state
                .tray_available
                .store(available, Ordering::Relaxed);
            if !available {
                context.state.show_window.store(true, Ordering::Relaxed);
                context.state.log(
                    "Could not restore the tray icon after Explorer restarted. Showing the window.",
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
            let icon = LoadImageW(
                Some(instance.into()),
                PCWSTR(1 as _),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            )?;
            let mut context = Box::new(Context {
                state,
                capture,
                icon: HICON(icon.0),
                taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            });
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: w!("Snip2PhoneTrayWindow"),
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
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.context.data(self.window));
            let _ = DestroyWindow(self.window);
        }
    }
}

/// Reuse a running tray app on subsequent launches instead of competing for its hotkey.
pub(crate) fn open_existing(show: bool) -> bool {
    unsafe {
        let Ok(window) = FindWindowW(w!("Snip2PhoneTrayWindow"), PCWSTR::null()) else {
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
            icon: HICON::default(),
            taskbar_created: 0,
        };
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
