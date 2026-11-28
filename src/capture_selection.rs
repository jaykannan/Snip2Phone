use crate::ui::{CaptureMode, State};
use std::{
    cell::RefCell,
    io::Cursor,
    sync::{Arc, atomic::Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::{BOOL, w},
};

#[derive(Clone, Copy)]
enum Target {
    Rectangle(RECT),
    Window(u32),
}

struct Selector {
    mode: CaptureMode,
    desktop: RECT,
    anchor: Option<POINT>,
    outline: Option<RECT>,
    hovered_window: Option<u32>,
    selected: Option<Target>,
    app: Arc<State>,
}

thread_local! {
    static SELECTOR: RefCell<Option<Selector>> = const { RefCell::new(None) };
}

struct WindowQuery {
    cursor: POINT,
    overlay: HWND,
    found: Option<(u32, RECT)>,
}

unsafe extern "system" fn window_at_cursor(hwnd: HWND, data: LPARAM) -> BOOL {
    // EnumWindows invokes this callback synchronously with our live stack data.
    let query = unsafe { &mut *(data.0 as *mut WindowQuery) };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if hwnd == query.overlay
            || pid == std::process::id()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return TRUE;
        }
        if GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return TRUE;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as _,
            size_of::<u32>() as u32,
        );
        if cloaked != 0 || GetWindowTextLengthW(hwnd) == 0 {
            return TRUE;
        }
        let mut class = [0u16; 128];
        let count = GetClassNameW(hwnd, &mut class);
        if matches!(
            String::from_utf16_lossy(&class[..count as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return TRUE;
        }
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut _ as _,
            size_of::<RECT>() as u32,
        )
        .is_err()
            && GetWindowRect(hwnd, &mut rect).is_err()
        {
            return TRUE;
        }
        if query.cursor.x >= rect.left
            && query.cursor.x < rect.right
            && query.cursor.y >= rect.top
            && query.cursor.y < rect.bottom
        {
            query.found = Some((hwnd.0 as u32, rect));
            return FALSE;
        }
    }
    TRUE
}

fn update_outline(hwnd: HWND) {
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_err() {
        return;
    }
    SELECTOR.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(selector) = slot.as_mut() else {
            return;
        };
        if selector.mode == CaptureMode::Window {
            let mut query = WindowQuery {
                cursor,
                overlay: hwnd,
                found: None,
            };
            unsafe {
                let _ = EnumWindows(
                    Some(window_at_cursor),
                    LPARAM(&mut query as *mut _ as isize),
                );
            }
            selector.hovered_window = query.found.map(|(id, _)| id);
            selector.outline = query.found.map(|(_, rect)| rect);
        } else if let Some(anchor) = selector.anchor {
            cursor.x = cursor
                .x
                .clamp(selector.desktop.left, selector.desktop.right);
            cursor.y = cursor
                .y
                .clamp(selector.desktop.top, selector.desktop.bottom);
            selector.outline = Some(RECT {
                left: anchor.x.min(cursor.x),
                top: anchor.y.min(cursor.y),
                right: anchor.x.max(cursor.x),
                bottom: anchor.y.max(cursor.y),
            });
        }
    });
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        FillRect(dc, &client, HBRUSH(GetStockObject(BLACK_BRUSH).0));
        let _ = SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00ffffff));
        let font = CreateFontW(
            -22,
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SELECTOR.with(|slot| {
            let slot = slot.borrow();
            let Some(selector) = slot.as_ref() else {
                return;
            };
            let instruction = if selector.mode == CaptureMode::Window {
                "Click a window to capture it. Esc to cancel."
            } else {
                "Drag to select a rectangle. Esc to cancel."
            };
            let mut text: Vec<u16> = instruction.encode_utf16().collect();
            let mut label = RECT {
                left: 32 - selector.desktop.left,
                top: 32 - selector.desktop.top,
                right: 750 - selector.desktop.left,
                bottom: 75 - selector.desktop.top,
            };
            DrawTextW(
                dc,
                &mut text,
                &mut label,
                DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
            );
            if let Some(rect) = selector.outline {
                let pen = CreatePen(PS_SOLID, 3, COLORREF(0x00d1efa4));
                let old_pen = SelectObject(dc, pen.into());
                let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
                let _ = Rectangle(
                    dc,
                    rect.left - selector.desktop.left,
                    rect.top - selector.desktop.top,
                    rect.right - selector.desktop.left,
                    rect.bottom - selector.desktop.top,
                );
                SelectObject(dc, old_brush);
                SelectObject(dc, old_pen);
                let _ = DeleteObject(pen.into());
            }
        });
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &paint);
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            unsafe {
                paint(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            update_outline(hwnd);
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN if wp.0 == VK_ESCAPE.0 as usize => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let mut cursor = POINT::default();
            if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
                SELECTOR.with(|slot| {
                    if let Some(selector) = slot.borrow_mut().as_mut() {
                        selector.anchor = Some(cursor);
                    }
                });
                unsafe {
                    SetCapture(hwnd);
                }
                update_outline(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            update_outline(hwnd);
            let done = SELECTOR.with(|slot| {
                let mut slot = slot.borrow_mut();
                let Some(selector) = slot.as_mut() else {
                    return false;
                };
                selector.selected = if selector.mode == CaptureMode::Window {
                    selector.hovered_window.map(Target::Window)
                } else {
                    selector
                        .outline
                        .filter(|rect| rect.right - rect.left >= 2 && rect.bottom - rect.top >= 2)
                        .map(Target::Rectangle)
                };
                selector.selected.is_some()
            });
            unsafe {
                let _ = ReleaseCapture();
            }
            if done {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            } else {
                SELECTOR.with(|slot| {
                    if let Some(selector) = slot.borrow_mut().as_mut() {
                        selector.anchor = None;
                        selector.outline = None;
                    }
                });
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            let cancel = SELECTOR.with(|slot| {
                slot.borrow().as_ref().is_some_and(|selector| {
                    selector.app.closed.load(Ordering::Relaxed)
                        || selector.app.stop.load(Ordering::Relaxed)
                })
            });
            if cancel || unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } < 0 {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP | WM_CLOSE => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wp, lp) },
    }
}

fn select(mode: CaptureMode, app: Arc<State>) -> Result<Option<Target>, String> {
    let desktop = unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    };
    if desktop.right <= desktop.left || desktop.bottom <= desktop.top {
        return Err("No desktop is available for selection".into());
    }
    SELECTOR.with(|slot| {
        *slot.borrow_mut() = Some(Selector {
            mode,
            desktop,
            anchor: None,
            outline: None,
            hovered_window: None,
            selected: None,
            app,
        })
    });
    let result = (|| -> windows::core::Result<()> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("Snip2PhoneSelection");
            let definition = WNDCLASSW {
                hInstance: instance.into(),
                lpszClassName: class,
                lpfnWndProc: Some(procedure),
                hCursor: LoadCursorW(
                    None,
                    if mode == CaptureMode::Window {
                        IDC_HAND
                    } else {
                        IDC_CROSS
                    },
                )?,
                ..Default::default()
            };
            // A previously registered class is reused for subsequent captures.
            RegisterClassW(&definition);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class,
                w!("Snip2Phone selection"),
                WS_POPUP,
                desktop.left,
                desktop.top,
                desktop.right - desktop.left,
                desktop.bottom - desktop.top,
                None,
                None,
                Some(instance.into()),
                None,
            )?;
            if let Err(error) = SetLayeredWindowAttributes(hwnd, COLORREF(0), 145, LWA_ALPHA) {
                let _ = DestroyWindow(hwnd);
                // This thread's selector owns its WM_QUIT message.
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, WM_QUIT, WM_QUIT, PM_REMOVE);
                return Err(error);
            }
            SetTimer(Some(hwnd), 1, 50, None);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
            let mut message = MSG::default();
            loop {
                let status = GetMessageW(&mut message, None, 0, 0).0;
                if status == -1 {
                    let _ = DestroyWindow(hwnd);
                    return Err(windows::core::Error::from_thread());
                }
                if status == 0 {
                    break;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    })();
    let selection = SELECTOR.with(|slot| {
        slot.borrow_mut()
            .take()
            .and_then(|selector| selector.selected)
    });
    result.map_err(|error| format!("Could not show the capture selector: {error}"))?;
    Ok(selection)
}

pub(crate) fn capture(mode: CaptureMode, app: Arc<State>) -> Result<Option<Vec<u8>>, String> {
    let _physical = crate::screen_capture::PhysicalPixels::new();
    let Some(target) = select(mode, app)? else {
        return Ok(None);
    };
    // Remove the selector from the composed desktop before reading pixels.
    unsafe {
        let _ = DwmFlush();
    }
    let image = match target {
        Target::Window(id) => {
            let window = xcap::Window::all()
                .map_err(|error| error.to_string())?
                .into_iter()
                .find(|window| window.id().ok() == Some(id))
                .ok_or("The selected window closed before it could be captured")?;
            window
                .capture_image()
                .map_err(|error| format!("Window capture failed: {error}"))?
        }
        Target::Rectangle(rect) => {
            crate::screen_capture::capture_rectangle(crate::screen_capture::CaptureRect {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            })?
        }
    };
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    Ok(Some(bytes.into_inner()))
}
