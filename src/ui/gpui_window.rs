use super::{CaptureMode, CaptureVisibility, State, View};
use gpui::{
    App, Application, BorderStyle, Bounds, Context, Div, FontWeight, IntoElement, MouseButton,
    PathPromptOptions, Render, ScrollHandle, Stateful, TitlebarOptions, Window, WindowBounds,
    WindowOptions, canvas, div, fill, point, prelude::*, px, quad, rgb, size,
};
use std::{
    rc::Rc,
    sync::{Arc, atomic::Ordering, mpsc::Sender},
    time::Duration,
};
const BACKGROUND: u32 = 0x10151b;
const PANEL: u32 = 0x191f27;
const BORDER: u32 = 0x2b343e;
const TEXT: u32 = 0xeef3f5;
const MUTED: u32 = 0x93a1ad;
const MINT: u32 = 0xa4efd1;
struct ShareWindow {
    state: Arc<State>,
    capture: Sender<()>,
    activity: ScrollHandle,
    log_revision: u64,
    activity_open: bool,
    brand_icon: Arc<gpui::Image>,
    _tray: Option<crate::tray::Tray>,
}
fn button(
    id: &'static str,
    label: impl IntoElement,
    enabled: bool,
    primary: bool,
    activate: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let activate = Rc::new(activate);
    let click = activate.clone();
    div()
        .id(id)
        .focusable()
        .flex()
        .items_center()
        .justify_center()
        .h(px(42.))
        .px_4()
        .rounded_lg()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .bg(rgb(if primary { MINT } else { PANEL }))
        .text_color(rgb(if primary { BACKGROUND } else { TEXT }))
        .border_1()
        .border_color(rgb(if primary { MINT } else { BORDER }))
        .when(!enabled, |element| element.opacity(0.35))
        .when(enabled, |element| {
            element
                .cursor_pointer()
                .hover(|element| element.bg(rgb(if primary { 0xbdf7df } else { 0x26313b })))
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            if enabled {
                click(window, cx);
            }
        })
        .on_key_down(move |event, window, cx| {
            if enabled && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                activate(window, cx);
                cx.stop_propagation();
            }
        })
        .child(label)
}
fn release_notes_dialog(
    state: Arc<State>,
    notes: &crate::updater::ReleaseNotes,
) -> impl IntoElement {
    let close_state = state.clone();
    let backdrop_state = state.clone();
    let url = notes.url();
    let mut body = div()
        .id("release-notes-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .text_size(px(13.))
        .line_height(px(20.))
        .text_color(rgb(TEXT));
    for line in notes.body.lines().take(400) {
        let trimmed = line.trim_start();
        let heading = trimmed.starts_with('#');
        let text = if heading {
            trimmed.trim_start_matches('#').trim_start().to_string()
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            format!("• {item}")
        } else {
            line.to_string()
        };
        body = body.child(
            div()
                .min_h(px(if text.is_empty() { 10. } else { 20. }))
                .when(heading, |line| {
                    line.mt_3()
                        .mb_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(MINT))
                })
                .child(text),
        );
    }
    if notes.body.lines().count() > 400 {
        body = body.child(
            div()
                .mt_3()
                .text_color(rgb(MUTED))
                .child("Open GitHub for the complete release notes."),
        );
    }
    div()
        .id("release-notes-overlay")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_5()
        .bg(gpui::rgba(0x000000b8))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            backdrop_state.view.lock().unwrap().updates.notes_open = false;
            cx.refresh_windows();
        })
        .child(
            div()
                .id("release-notes-card")
                .flex()
                .flex_col()
                .gap_3()
                .w_full()
                .h_full()
                .max_h(px(540.))
                .p_4()
                .rounded_xl()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(BORDER))
                .shadow_lg()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(MINT))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("WHAT’S NEW · v{}", notes.version)),
                        )
                        .child(
                            button("close-release-notes", "×", true, false, move |_, cx| {
                                close_state.view.lock().unwrap().updates.notes_open = false;
                                cx.refresh_windows();
                            })
                            .h(px(28.))
                            .px_2(),
                        ),
                )
                .child(
                    div()
                        .text_size(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(notes.title.clone()),
                )
                .child(body)
                .child(
                    button(
                        "open-release-on-github",
                        "View on GitHub",
                        true,
                        false,
                        move |_, cx| cx.open_url(&url),
                    )
                    .h(px(34.)),
                ),
        )
}

fn capture_mode_icon(mode: CaptureMode, selected: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let color = rgb(if selected { BACKGROUND } else { TEXT });
            let rect = |x, y, width, height| {
                Bounds::new(
                    bounds.origin + point(px(x), px(y)),
                    size(px(width), px(height)),
                )
            };
            match mode {
                CaptureMode::Screen => {
                    window.paint_quad(quad(
                        rect(1., 1., 14., 10.),
                        px(1.),
                        gpui::transparent_black(),
                        px(1.3),
                        color,
                        BorderStyle::Solid,
                    ));
                    window.paint_quad(fill(rect(7., 11., 2., 3.), color));
                    window.paint_quad(fill(rect(4., 14., 8., 1.), color));
                }
                CaptureMode::Rectangle => {
                    for (x, y, width, height) in [
                        (1., 1., 5., 1.5),
                        (1., 1., 1.5, 5.),
                        (10., 1., 5., 1.5),
                        (13.5, 1., 1.5, 5.),
                        (1., 13.5, 5., 1.5),
                        (1., 10., 1.5, 5.),
                        (10., 13.5, 5., 1.5),
                        (13.5, 10., 1.5, 5.),
                    ] {
                        window.paint_quad(fill(rect(x, y, width, height), color));
                    }
                }
                CaptureMode::Window => {
                    window.paint_quad(quad(
                        rect(1., 1., 14., 14.),
                        px(1.),
                        gpui::transparent_black(),
                        px(1.3),
                        color,
                        BorderStyle::Solid,
                    ));
                    window.paint_quad(fill(rect(1., 5., 14., 1.3), color));
                    window.paint_quad(fill(rect(3., 2.5, 2., 1.2), color));
                }
            }
        },
    )
    .size(px(16.))
    .flex_none()
}
fn illustration() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let at = |x, y, width, height| {
                Bounds::new(
                    bounds.origin + point(px(x), px(y)),
                    size(px(width), px(height)),
                )
            };
            let mut rectangle = |x, y, width, height, radius, background, border| {
                window.paint_quad(quad(
                    at(x, y, width, height),
                    px(radius),
                    rgb(background),
                    px(1.),
                    rgb(border),
                    BorderStyle::Solid,
                ));
            };
            rectangle(8., 28., 156., 106., 12., 0x1d2832, 0x435460);
            rectangle(19., 39., 134., 82., 5., 0x131c24, 0x293a47);
            rectangle(39., 56., 65., 5., 2., 0x627c89, 0x627c89);
            rectangle(39., 70., 92., 5., 2., 0x344c59, 0x344c59);
            rectangle(39., 84., 48., 5., 2., 0x344c59, 0x344c59);
            rectangle(0., 137., 172., 6., 3., 0x506571, 0x506571);
            rectangle(176., 5., 62., 116., 12., 0x1d302f, 0x719c90);
            rectangle(183., 14., 48., 95., 6., 0x142321, 0x27463e);
            rectangle(198., 111., 18., 3., 1., MINT, MINT);
            rectangle(124., 81., 78., 42., 12., MINT, MINT);
            // A simple screen-to-phone arrow, drawn with GPU primitives.
            window.paint_quad(fill(at(145., 100., 30., 3.), rgb(BACKGROUND)));
            for step in 0..7 {
                window.paint_quad(fill(
                    at(169. + step as f32, 95. + step as f32, 3., 3.),
                    rgb(BACKGROUND),
                ));
                window.paint_quad(fill(
                    at(169. + step as f32, 106. - step as f32, 3., 3.),
                    rgb(BACKGROUND),
                ));
            }
        },
    )
    .w(px(240.))
    .h(px(158.))
}
fn qr_card(qr: qrcode::QrCode) -> impl IntoElement {
    let dimension = ((qr.width() + 8) * 4).clamp(204, 320) as f32;
    div()
        .p(px(16.))
        .rounded_xl()
        .bg(rgb(0xffffff))
        .shadow_md()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let count = qr.width();
                    let scale = (f32::from(bounds.size.width) / (count + 8) as f32)
                        .floor()
                        .max(1.);
                    let offset = (f32::from(bounds.size.width) - (count + 8) as f32 * scale) / 2.;
                    for y in 0..count {
                        for x in 0..count {
                            if qr[(x, y)] == qrcode::Color::Dark {
                                let origin = bounds.origin
                                    + point(
                                        px(offset + (x + 4) as f32 * scale),
                                        px(offset + (y + 4) as f32 * scale),
                                    );
                                window.paint_quad(fill(
                                    Bounds::new(origin, size(px(scale), px(scale))),
                                    rgb(0x10151b),
                                ));
                            }
                        }
                    }
                },
            )
            .size(px(dimension)),
        )
}
fn native_handle(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    let handle = raw_window_handle::HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        raw_window_handle::RawWindowHandle::Win32(handle) => {
            Some(windows::Win32::Foundation::HWND(handle.hwnd.get() as _))
        }
        _ => None,
    }
}

fn show_window(window: &Window) {
    window.activate_window();
    if let Some(handle) = native_handle(window) {
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::*;
            let _ = ShowWindow(
                handle,
                if IsIconic(handle).as_bool() {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
        }
    }
}

fn hide_window(window: &Window, state: &State) {
    {
        let mut view = state.view.lock().unwrap();
        if view.recording_hotkey {
            view.recording_hotkey = false;
            view.hotkey_candidate = None;
            view.pending_hotkey = None;
            view.hotkey_message = "Shortcut change cancelled.".into();
        }
    }
    if state.tray_available.load(Ordering::Relaxed)
        && let Some(handle) = native_handle(window)
    {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(
                handle,
                windows::Win32::UI::WindowsAndMessaging::SW_HIDE,
            );
        }
    } else {
        // Keep the taskbar button reachable if a notification-area icon cannot be created.
        window.minimize_window();
    }
}

fn choose_folder(state: Arc<State>, start_share: bool, cx: &mut App) {
    let response = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Choose a folder managed by your cloud sync client".into()),
    });
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(paths))) = response.await
            && let Some(path) = paths.into_iter().next()
            && !state.closed.load(Ordering::Relaxed)
        {
            state.update_cloud_settings(|settings| {
                if settings.folder.as_ref() != Some(&path) {
                    settings.folder_link = None;
                }
                settings.folder = Some(path);
            });
            if start_share && state.view.lock().unwrap().can_use_cloud {
                state.cloud_requested.store(true, Ordering::Relaxed);
            }
        }
    })
    .detach();
}
fn choose_receive_folder(state: Arc<State>, tool_mode: bool, cx: &mut App) {
    let response = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Choose where phone uploads and text notes are saved".into()),
    });
    cx.spawn(async move |_| {
        if let Ok(Ok(Some(paths))) = response.await
            && let Some(path) = paths.into_iter().next()
            && !state.closed.load(Ordering::Relaxed)
        {
            state.update_cloud_settings(|settings| {
                if tool_mode {
                    settings.receive_tool_folder = Some(path);
                } else {
                    settings.receive_snip_folder = Some(path);
                }
            });
        }
    })
    .detach();
}
fn checkbox(
    id: &'static str,
    label: &'static str,
    checked: bool,
    activate: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    button(
        id,
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(if checked { MINT } else { MUTED }))
                    .bg(rgb(if checked { MINT } else { BACKGROUND }))
                    .text_color(rgb(BACKGROUND))
                    .child(if checked { "✓" } else { "" }),
            )
            .child(label),
        true,
        false,
        activate,
    )
    .justify_start()
    .h(px(30.))
    .px_1()
    .border_0()
}
impl ShareWindow {
    fn receive_settings(&self, view: &View) -> impl IntoElement {
        let mut panel = div().flex_none().flex().flex_col().gap_2().p_3().rounded_lg()
            .bg(rgb(PANEL)).border_1().border_color(rgb(BORDER))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Phone → computer"))
            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child("Images, videos and text notes arrive here. Received files are kept; screenshot cleanup does not delete them."));
        for (tool, name, change_id, reset_id) in [
            (
                false,
                "Snip2Phone · default: Downloads",
                "receive-snip-folder",
                "receive-snip-default",
            ),
            (
                true,
                "Tool2Phone · default: Screenshots",
                "receive-tool-folder",
                "receive-tool-default",
            ),
        ] {
            let state = self.state.clone();
            let reset = self.state.clone();
            let custom = if tool {
                view.cloud_settings.receive_tool_folder.is_some()
            } else {
                view.cloud_settings.receive_snip_folder.is_some()
            };
            let folder = crate::receive::destination(&view.cloud_settings, tool)
                .map(|p| p.display().to_string())
                .unwrap_or_else(|error| error);
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .mt_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(folder),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                button(change_id, "Change folder", true, false, move |_, cx| {
                                    choose_receive_folder(state.clone(), tool, cx)
                                })
                                .h(px(28.))
                                .text_size(px(11.)),
                            )
                            .child(
                                button(reset_id, "Use default", custom, false, move |_, cx| {
                                    reset.update_cloud_settings(|settings| {
                                        if tool {
                                            settings.receive_tool_folder = None;
                                        } else {
                                            settings.receive_snip_folder = None;
                                        }
                                    });
                                    cx.refresh_windows();
                                })
                                .h(px(28.))
                                .text_size(px(11.)),
                            ),
                    ),
            );
        }
        if !view.incoming_message.is_empty() {
            panel = panel.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MINT))
                    .child(view.incoming_message.clone()),
            );
        }
        if let Some(path) = &view.last_received {
            let path = path.clone();
            panel = panel.child(
                button(
                    "show-received-file",
                    "Show last received file",
                    true,
                    false,
                    move |_, cx| cx.reveal_path(&path),
                )
                .h(px(30.)),
            );
        }
        panel
    }
    fn app_mode_selector(&self, view: &View) -> impl IntoElement {
        let mut modes = div()
            .flex_none()
            .flex()
            .gap_2()
            .p_1()
            .rounded_lg()
            .bg(rgb(0x0e1318));
        for (id, title, subtitle, tool_mode) in [
            (
                "mode-snip2phone",
                "Snip2Phone",
                "Capture with this app",
                false,
            ),
            (
                "mode-tool2phone",
                "Tool2Phone",
                "Use Windows Snipping Tool",
                true,
            ),
        ] {
            let state = self.state.clone();
            let selected = view.cloud_settings.tool2phone_enabled == tool_mode;
            modes = modes.child(
                button(
                    id,
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .items_start()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(div().text_size(px(10.)).child(subtitle)),
                    !view.busy && !view.finished && !view.recording_hotkey,
                    selected,
                    move |_, cx| {
                        state.select_tool2phone_mode(tool_mode);
                        cx.refresh_windows();
                    },
                )
                .flex_1()
                .h(px(54.))
                .px_3(),
            );
        }
        modes
    }

    fn tool2phone_instructions(
        &self,
        waiting: bool,
        listening: bool,
        view: &View,
    ) -> impl IntoElement {
        let shortcut_age = view.tool2phone_shortcut_at.map(|at| at.elapsed().as_secs());
        let received = shortcut_age.is_some();
        let highlighted = waiting || shortcut_age.is_some_and(|seconds| seconds < 5);
        let shortcut_indicator = div()
            .flex()
            .items_center()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(rgb(if highlighted { 0x253e38 } else { BACKGROUND }))
            .border_1()
            .border_color(rgb(if highlighted { MINT } else { BORDER }))
            .child(
                div()
                    .flex_none()
                    .size(px(10.))
                    .rounded_full()
                    .bg(rgb(if received { MINT } else { MUTED })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if received { MINT } else { TEXT }))
                            .child(if received {
                                "✓ Win+Shift+S received"
                            } else {
                                "Waiting for Win+Shift+S"
                            }),
                    )
                    .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(
                        match shortcut_age {
                            Some(seconds) if waiting => format!(
                                "Press #{} · waiting for clipboard image · {}s left",
                                view.tool2phone_shortcut_count,
                                30u64.saturating_sub(seconds)
                            ),
                            Some(seconds) => format!(
                                "Press #{} · last detected {seconds}s ago",
                                view.tool2phone_shortcut_count
                            ),
                            None => "No shortcut detected in this mode yet".to_string(),
                        },
                    )),
            );
        let mut steps = div().flex().gap_2().w_full();
        for (label, highlighted) in [
            ("1 · Snip", waiting || (!view.busy && view.qr.is_none())),
            ("2 · Clipboard", view.busy && view.qr.is_none()),
            ("3 · Scan", view.qr.is_some()),
        ] {
            steps = steps.child(
                div()
                    .flex_1()
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(if highlighted { 0x253e38 } else { PANEL }))
                    .text_color(rgb(if highlighted { MINT } else { MUTED }))
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(label),
            );
        }
        div().flex_none().flex().flex_col().gap_3().p_3().rounded_lg().bg(rgb(PANEL))
            .border_1().border_color(rgb(BORDER))
            .child(div().flex().items_center().justify_between()
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child("WINDOWS SNIPPING TOOL"))
                .child(div().text_size(px(11.)).text_color(rgb(if listening { MINT } else { MUTED }))
                    .child(if waiting { "Waiting for image…" } else if listening { "Listening" } else { "Unavailable" })))
            .child(div().text_size(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(MINT)).child("Win + Shift + S"))
            .child(shortcut_indicator)
            .child(steps)
            .child(div().text_size(px(11.)).line_height(px(16.)).text_color(rgb(MUTED)).child((if !crate::tool2phone::allowed() {
                "This isolated session leaves Windows snips to the installed app. Restart with --enable-tool2phone for an explicit local test."
            } else if !listening { view.tool2phone_message.as_str() }
            else if waiting { "Finish your selection within 30 seconds. Escape cancels; a new clipboard image is required." }
            else { "Snip normally in Windows. A new clipboard image within 30 seconds sends a QR toast to Windows. It expires after 45 seconds; your share stays in the tray. Windows notification settings control banner display." }).to_string()))
            .when(listening && !view.tool2phone_message.is_empty(), |panel| panel.child(
                div().text_size(px(11.)).line_height(px(16.)).text_color(rgb(MINT)).child(view.tool2phone_message.clone())
            ))
    }

    fn sharing_timeout_settings(&self, view: &View) -> impl IntoElement {
        let state = self.state.clone();
        let mut panel = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Sharing timeout"),
            )
            .child(checkbox(
                "stop-idle-sharing",
                "Stop sharing when idle",
                view.cloud_settings.stop_sharing_when_idle,
                move |_, cx| {
                    state.update_cloud_settings(|settings| {
                        settings.stop_sharing_when_idle = !settings.stop_sharing_when_idle
                    });
                    cx.refresh_windows();
                },
            ));
        if view.cloud_settings.stop_sharing_when_idle {
            let mut durations = div().flex().gap_1();
            for (id, label, minutes) in [
                ("idle-1", "1 min", 1),
                ("idle-5", "5 min", 5),
                ("idle-15", "15 min", 15),
                ("idle-60", "1 hour", 60),
            ] {
                let state = self.state.clone();
                durations = durations.child(
                    button(
                        id,
                        label,
                        true,
                        view.cloud_settings.share_idle_minutes == minutes,
                        move |_, cx| {
                            state.update_cloud_settings(|settings| {
                                settings.share_idle_minutes = minutes
                            });
                            cx.refresh_windows();
                        },
                    )
                    .h(px(28.))
                    .px_2()
                    .flex_1(),
                );
            }
            panel = panel.child(durations);
        }
        panel.child(div().text_size(px(11.)).line_height(px(16.)).text_color(rgb(MUTED)).child(
            "Starts when sharing is ready, even if nobody opens it. Phone activity restarts the timer; uploads finish first. Returns to capture without changing your mode. Sleep time counts. Saved files follow cleanup settings; cloud provider links remain under your control."
        ))
    }
    fn cloud_settings(&self, view: &View) -> impl IntoElement {
        let state = self.state.clone();
        let mut panel = div().flex_none().flex().flex_col().gap_2().p_3()
            .rounded_lg().bg(rgb(PANEL)).border_1().border_color(rgb(BORDER))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Cloud fallback & cleanup"))
            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(
                "Choose a OneDrive, Google Drive or iCloud sync folder. Used only when you select the button below the LAN QR.",
            ))
            .child(button("choose-cloud-folder", if view.cloud_settings.folder.is_some() { "Change sync folder" } else { "Choose sync folder" }, !view.cloud_active, false,
                move |_, cx| choose_folder(state.clone(), false, cx)).h(px(32.)));
        if let Some(folder) = &view.cloud_settings.folder {
            let state = self.state.clone();
            panel = panel
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(folder.display().to_string()),
                )
                .child(
                    button(
                        "paste-folder-link",
                        if view.cloud_settings.folder_link.is_some() {
                            "Replace shared folder link"
                        } else {
                            "Paste shared folder link"
                        },
                        true,
                        false,
                        move |_, cx| {
                            let text = cx
                                .read_from_clipboard()
                                .and_then(|item| item.text())
                                .unwrap_or_default();
                            match crate::cloud::validate_link(&text) {
                                Ok(link) => {
                                    state.update_cloud_settings(|settings| {
                                        settings.folder_link = Some(link.clone())
                                    });
                                    state.set_cloud_link(link, true);
                                }
                                Err(error) => state.view.lock().unwrap().cloud_message = error,
                            }
                            cx.refresh_windows();
                        },
                    )
                    .h(px(32.)),
                );
        }
        if let Some(path) = &view.saved_path {
            let path = path.clone();
            let state = self.state.clone();
            panel = panel
                .child(
                    button(
                        "open-saved-copy",
                        "Show saved screenshot",
                        true,
                        false,
                        move |_, cx| cx.reveal_path(&path),
                    )
                    .h(px(32.)),
                )
                .child(
                    button(
                        "paste-image-link",
                        "Paste image link",
                        true,
                        true,
                        move |_, cx| {
                            let text = cx
                                .read_from_clipboard()
                                .and_then(|item| item.text())
                                .unwrap_or_default();
                            state.set_cloud_link(text, false);
                            cx.refresh_windows();
                        },
                    )
                    .h(px(32.)),
                );
        }
        let state = self.state.clone();
        panel = panel.child(checkbox(
            "delete-on-close",
            "Delete opened copies when app quits",
            view.cloud_settings.delete_on_close,
            move |_, cx| {
                state.update_cloud_settings(|settings| {
                    settings.delete_on_close = !settings.delete_on_close
                });
                cx.refresh_windows();
            },
        ));
        let state = self.state.clone();
        panel = panel.child(checkbox(
            "delete-timeout",
            "Delete screenshot after timeout",
            view.cloud_settings.delete_after_timeout,
            move |_, cx| {
                state.update_cloud_settings(|settings| {
                    settings.delete_after_timeout = !settings.delete_after_timeout
                });
                cx.refresh_windows();
            },
        ));
        if view.cloud_settings.delete_after_timeout {
            let mut durations = div().flex().gap_1();
            for (id, label, minutes) in [
                ("ttl-1", "1 min", 1),
                ("ttl-5", "5 min", 5),
                ("ttl-15", "15 min", 15),
                ("ttl-60", "1 hour", 60),
            ] {
                let state = self.state.clone();
                durations = durations.child(
                    button(
                        id,
                        label,
                        true,
                        view.cloud_settings.timeout_minutes == minutes,
                        move |_, cx| {
                            state.update_cloud_settings(|settings| {
                                settings.timeout_minutes = minutes
                            });
                            cx.refresh_windows();
                        },
                    )
                    .h(px(28.))
                    .px_2()
                    .flex_1(),
                );
            }
            panel = panel.child(durations);
        }
        panel.child(div().text_size(px(11.)).line_height(px(16.)).text_color(rgb(MUTED)).child(
            "Cleanup waits until the image is opened. Timeout starts then and runs while this app is open. Unopened copies are kept on quit. Originals are preserved; synced deletion follows your cloud client.",
        )).when(!view.cloud_message.is_empty(), |panel| panel.child(div().text_size(px(11.)).text_color(rgb(MINT)).child(view.cloud_message.clone())))
    }
    fn tabs(&self, view: &View) -> impl IntoElement {
        let mut tabs = div().flex().gap_1().p_1().rounded_lg().bg(rgb(0x0e1318));
        for (id, label, use_ip_address) in [
            ("hostname-qr", "Friendly name", false),
            ("ip-qr", "IP address", true),
        ] {
            let state = self.state.clone();
            let selected = view.use_ip_address == use_ip_address;
            tabs = tabs.child(
                div()
                    .id(id)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(32.))
                    .rounded_md()
                    .text_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .bg(rgb(if selected { 0x303d46 } else { 0x0e1318 }))
                    .text_color(rgb(if selected { TEXT } else { MUTED }))
                    .cursor_pointer()
                    .hover(|element| element.font_weight(FontWeight::BOLD))
                    .on_click(move |_, _, cx| {
                        state.view.lock().unwrap().use_ip_address = use_ip_address;
                        cx.refresh_windows();
                    })
                    .child(div().w_full().text_center().child(label)),
            );
        }
        tabs
    }
}
impl Render for ShareWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.state.view.lock().unwrap();
        if self.log_revision != view.log_revision {
            self.activity.scroll_to_bottom();
            self.log_revision = view.log_revision;
        }
        let active = view.qr.is_some();
        let tool_mode = view.cloud_settings.tool2phone_enabled;
        let waiting_for_snip = self.state.tool2phone_waiting.load(Ordering::Relaxed);
        let listening = self.state.tool2phone_listening.load(Ordering::Relaxed);
        let app_title = if tool_mode {
            match crate::session::current().kind {
                crate::session::Kind::Development => "Tool2Phone · Dev",
                crate::session::Kind::Portable => "Tool2Phone · Portable",
                crate::session::Kind::Installed => "Tool2Phone",
            }
        } else {
            crate::session::current().label
        };
        window.set_window_title(app_title);
        let can_capture = !view.busy && !view.finished && !view.recording_hotkey;
        let phase = if view.recording_hotkey {
            "Recording"
        } else if view.image_opened_at.is_some() {
            "Opened"
        } else if view.client_connected {
            "Connected"
        } else if active {
            "Sharing"
        } else if view.busy {
            "Working"
        } else {
            if tool_mode {
                if waiting_for_snip {
                    "Snipping"
                } else if listening {
                    "Listening"
                } else {
                    "Unavailable"
                }
            } else {
                "Ready"
            }
        };
        let heading = if view.receiving_only {
            if active {
                "Send something from your phone."
            } else {
                "Preparing your receive link…"
            }
        } else if tool_mode {
            if view.image_opened_at.is_some() {
                "Your snip reached your phone."
            } else if active {
                "Your Windows snip is ready."
            } else if view.busy {
                "Preparing your Windows snip…"
            } else if waiting_for_snip {
                "Finish your Windows snip."
            } else {
                "Windows snips to phone."
            }
        } else if active {
            "Your image is ready."
        } else if view.busy {
            "Preparing your share…"
        } else {
            "Screen to phone."
        };
        let state = self.state.clone();
        let capture = self.capture.clone();
        let mut controls = div().flex().gap_2().w_full();
        if view.busy {
            controls = controls.child(
                button("stop", "Stop sharing", true, false, move |_, _| {
                    state.stop.store(true, Ordering::Relaxed);
                })
                .flex_1(),
            );
        } else if tool_mode {
            controls = controls.child(
                button(
                    "tool-listen-in-tray",
                    "Keep listening in tray",
                    listening,
                    true,
                    {
                        let state = self.state.clone();
                        move |window, _| hide_window(window, &state)
                    },
                )
                .flex_1(),
            );
        } else {
            controls = controls.child(
                button(
                    "capture",
                    match view.capture_mode {
                        CaptureMode::Screen => {
                            if view.all_screens {
                                "Capture all screens"
                            } else {
                                "Capture screen"
                            }
                        }
                        CaptureMode::Rectangle => "Capture rectangle",
                        CaptureMode::Window => "Capture window",
                    },
                    can_capture,
                    true,
                    move |_, _| {
                        state.request_capture(&capture, crate::screen_capture::cursor_position());
                    },
                )
                .flex_1(),
            );
        }
        if !view.busy {
            let state = self.state.clone();
            let capture = self.capture.clone();
            controls = controls.child(
                button(
                    "receive-from-phone",
                    "Receive from phone",
                    can_capture,
                    false,
                    move |_, _| state.request_receive(&capture),
                )
                .flex_1(),
            );
        }
        let displayed = if view.use_ip_address {
            &view.ip_qr
        } else {
            &view.qr
        };
        let mut share_card = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .w_full()
            .min_h(px(258.))
            .py_4()
            .rounded_xl()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER));
        if let Some(qr) = displayed {
            share_card = share_card.child(qr_card(qr.clone()));
        } else {
            share_card = share_card
                .when(!tool_mode, |card| card.child(illustration()))
                .when(tool_mode, |card| {
                    card.child(
                        div()
                            .size(px(112.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_xl()
                            .bg(rgb(0x253e38))
                            .text_color(rgb(MINT))
                            .text_size(px(32.))
                            .font_weight(FontWeight::BOLD)
                            .child("QR"),
                    )
                })
                .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child(
                    if view.cloud_active {
                        "Paste a provider sharing link below"
                    } else if view.busy {
                        "Setting up your local connection"
                    } else if tool_mode {
                        if waiting_for_snip {
                            "Waiting for your new clipboard image"
                        } else {
                            "Your Windows snip’s QR will appear here"
                        }
                    } else {
                        "Capture your screen to begin"
                    },
                ));
        }
        let mut content = div()
            .id("content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_5()
            .pb_5()
            .pt_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.app_mode_selector(&view))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(27.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(heading),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(rgb(MUTED))
                            .child(if tool_mode && !view.busy && !active {
                                if waiting_for_snip { "Finish your selection in Windows. Your snip will be shared when its image reaches the clipboard.".to_string() }
                                else if listening { "Use Windows Snipping Tool as usual. Tool2Phone takes care of the QR and phone connection.".to_string() }
                                else { "The Windows snip listener is unavailable in this session. See the details below.".to_string() }
                            } else { view.status.clone() }),
                    ),
            )
            .when(tool_mode && !view.receiving_only, |content| content.child(self.tool2phone_instructions(waiting_for_snip, listening, &view)))
            .when(!tool_mode, |content| content.child({
                let mut modes = div().flex().gap_1().p_1().rounded_lg().bg(rgb(0x0e1318));
                for (id, label, mode) in [
                    ("capture-screen", "Screen", CaptureMode::Screen),
                    ("capture-rectangle", "Rectangle", CaptureMode::Rectangle),
                    ("capture-window", "Window", CaptureMode::Window),
                ] {
                    let selected = view.capture_mode == mode;
                    let state = self.state.clone();
                    modes = modes.child(
                        button(
                            id,
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(capture_mode_icon(mode, selected))
                                .child(label),
                            can_capture,
                            selected,
                            move |_, cx| {
                                state.view.lock().unwrap().capture_mode = mode;
                                cx.refresh_windows();
                            },
                        )
                        .flex_1()
                        .h(px(32.)),
                    );
                }
                modes
            }));
        if !tool_mode && view.capture_mode == CaptureMode::Screen {
            let state = self.state.clone();
            let checked = view.all_screens;
            let label = div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_sm()
                        .border_1()
                        .border_color(rgb(if checked { MINT } else { MUTED }))
                        .bg(rgb(if checked { MINT } else { BACKGROUND }))
                        .text_color(rgb(BACKGROUND))
                        .text_size(px(12.))
                        .child(if checked { "✓" } else { "" }),
                )
                .child("All screens");
            content = content.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        button("all-screens", label, can_capture, false, move |_, cx| {
                            let mut view = state.view.lock().unwrap();
                            view.all_screens = !view.all_screens;
                            drop(view);
                            cx.refresh_windows();
                        })
                        .h(px(30.))
                        .px_1()
                        .border_0()
                        .bg(rgb(BACKGROUND))
                        .justify_start(),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(if checked {
                                "All monitors in one image"
                            } else {
                                "Captures the monitor under your mouse"
                            }),
                    ),
            );
        }
        content = content.child(share_card);
        if active {
            let notification_state = self.state.clone();
            content = content.child(
                button(
                    "show-windows-qr",
                    "Show QR in Windows notification",
                    true,
                    false,
                    move |_, _| notification_state.show_qr_notification(),
                )
                .h(px(34.)),
            );
        }
        if !view.notification_message.is_empty() {
            content = content.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MINT))
                    .child(view.notification_message.clone()),
            );
            content = content.child(
                button(
                    "open-windows-notifications",
                    "Windows notification settings",
                    true,
                    false,
                    move |_, cx| cx.open_url("ms-settings:notifications"),
                )
                .h(px(28.))
                .text_size(px(11.)),
            );
        }
        if view.can_use_cloud {
            let state = self.state.clone();
            content = content.child(button(
                "cloud-fallback",
                "I can’t reach this on LAN",
                true,
                false,
                move |_, cx| {
                    if state.view.lock().unwrap().cloud_settings.folder.is_some() {
                        state.cloud_requested.store(true, Ordering::Relaxed);
                    } else {
                        choose_folder(state.clone(), true, cx);
                    }
                },
            ));
        }
        if active {
            if !view.cloud_active && view.url != view.ip_url {
                content = content.child(self.tabs(&view));
            }
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_center()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(view.network.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_family("Consolas")
                            .text_color(rgb(MINT))
                            .child(if view.use_ip_address {
                                view.ip_url.clone()
                            } else {
                                view.url.clone()
                            }),
                    ),
            );
        }
        if view.cloud_active && view.saved_path.is_some() && view.image_opened_at.is_none() {
            let state = self.state.clone();
            content = content.child(div().flex_none().flex().flex_col().gap_2()
                .child(button("confirm-cloud-opened", "I’ve opened the image on my phone", true, true, move |_, cx| {
                    state.mark_image_opened(true);
                    cx.refresh_windows();
                }))
                .child(div().text_size(px(11.)).text_color(rgb(MUTED))
                    .child("Cloud pages can’t report back here. Confirm after opening the image to enable cleanup.")));
        }
        content = content.child(controls);
        let hotkey_state = self.state.clone();
        let recording = view.recording_hotkey;
        let hotkey_settings = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(MUTED))
                                    .child("Capture shortcut"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(MINT))
                                    .child(view.hotkey.label()),
                            ),
                    )
                    .child(
                        button(
                            "change-hotkey",
                            if recording { "Cancel" } else { "Change hotkey" },
                            crate::session::current().hotkey_enabled
                                && !view.busy
                                && !view.finished,
                            false,
                            move |_, cx| {
                                let mut view = hotkey_state.view.lock().unwrap();
                                view.recording_hotkey = !view.recording_hotkey;
                                view.hotkey_candidate = None;
                                view.pending_hotkey = None;
                                view.hotkey_message = if view.recording_hotkey {
                                    "Preparing shortcut recorder…"
                                } else {
                                    "Shortcut change cancelled."
                                }
                                .into();
                                drop(view);
                                cx.refresh_windows();
                            },
                        )
                        .h(px(30.))
                        .text_size(px(11.)),
                    ),
            );
        if !tool_mode {
            content = content.child(hotkey_settings.when(
                !view.hotkey_message.is_empty(),
                |element| {
                    element.child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(rgb(MUTED))
                            .child(view.hotkey_message.clone()),
                    )
                },
            ));
        }
        content = content.child(self.sharing_timeout_settings(&view));
        content = content.child(self.receive_settings(&view));
        content = content.child(self.cloud_settings(&view));
        let update_state = self.state.clone();
        let check_state = self.state.clone();
        let download_state = self.state.clone();
        let install_state = self.state.clone();
        let ready = view.updates.ready();
        let mut update_panel = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Updates · v{}", env!("CARGO_PKG_VERSION"))),
            )
            .when(crate::updater::ENABLED, |panel| {
                panel.child(checkbox(
                    "automatic-updates",
                    "Automatically download updates",
                    view.updates.automatic,
                    move |_, cx| {
                        let automatic = !update_state.view.lock().unwrap().updates.automatic;
                        crate::updater::set_automatic(&update_state, automatic);
                        cx.refresh_windows();
                    },
                ))
            })
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(MUTED))
                    .child(view.updates.message.clone()),
            )
            .child(
                button(
                    "check-updates",
                    "Check for updates",
                    crate::updater::ENABLED && !view.updates.working,
                    false,
                    move |_, _| {
                        check_state.update_check.store(true, Ordering::Relaxed);
                    },
                )
                .h(px(32.)),
            );
        if ready {
            update_panel = update_panel.child(
                button(
                    "install-update",
                    "Install and restart",
                    !view.busy && !view.recording_hotkey && !view.updates.working,
                    true,
                    move |_, _| {
                        crate::updater::request_install(&install_state);
                    },
                )
                .h(px(32.)),
            );
        } else if view.updates.available.is_some() {
            update_panel = update_panel.child(
                button(
                    "download-update",
                    "Download update",
                    !view.updates.working,
                    true,
                    move |_, _| {
                        download_state
                            .update_download
                            .store(true, Ordering::Relaxed);
                    },
                )
                .h(px(32.)),
            );
        }
        let notes_state = self.state.clone();
        let has_notes = view.updates.notes.is_some();
        update_panel = update_panel.child(
            button(
                "release-notes",
                "Release notes",
                true,
                false,
                move |_, cx| {
                    if has_notes {
                        notes_state.view.lock().unwrap().updates.notes_open = true;
                        cx.refresh_windows();
                    } else {
                        cx.open_url(crate::updater::RELEASES);
                    }
                },
            )
            .h(px(30.)),
        );
        content = content.child(update_panel);
        let startup_state = self.state.clone();
        let quit_state = self.state.clone();
        content = content.child(div().flex_none().flex().flex_col().gap_2().p_3().rounded_lg()
            .bg(rgb(PANEL)).border_1().border_color(rgb(BORDER))
            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Background & startup"))
            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child(crate::session::current().notice.clone()))
            .when(crate::session::current().startup_allowed, |panel|panel.child(checkbox("start-with-windows", "Start with Windows", view.start_with_windows, move |_, cx| {
                let enabled = !startup_state.view.lock().unwrap().start_with_windows;
                startup_state.set_start_with_windows(enabled);
                cx.refresh_windows();
            })))
            .child(div().text_size(px(11.)).text_color(rgb(MUTED)).child("Starts in the notification area. Close or minimize hides this window; click the tray icon to reopen it. Quit exits and runs cleanup."))
            .when(!view.startup_message.is_empty(), |element| element.child(div().text_size(px(11.)).text_color(rgb(MINT)).child(view.startup_message.clone())))
            .child(button("quit-app", "Quit Snip2Phone", true, false, move |_, _| { quit_state.closed.store(true, Ordering::Relaxed); }).h(px(32.))));
        let logs_open = self.activity_open;
        let activity_header = div()
            .id("activity-toggle")
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.activity_open = !this.activity_open;
                cx.notify();
            }))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(MUTED))
                    .child("Activity"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child(if logs_open { "Hide −" } else { "Show +" }),
            );
        let mut activity = div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_1()
            .child(activity_header);
        if logs_open {
            let mut lines = div()
                .id("activity-log")
                .h(px(116.))
                .overflow_y_scroll()
                .track_scroll(&self.activity)
                .p_3()
                .rounded_lg()
                .bg(rgb(0x0c1116))
                .border_1()
                .border_color(rgb(0x242d36))
                .text_size(px(11.))
                .line_height(px(17.))
                .font_family("Consolas")
                .text_color(rgb(0x9cabb7));
            if view.logs.is_empty() {
                lines = lines.child("Waiting for activity…");
            }
            for line in &view.logs {
                let warning = line.contains("failed")
                    || line.contains("Could not")
                    || line.contains("required");
                lines = lines.child(
                    div()
                        .mb_1()
                        .when(warning, |element| element.text_color(rgb(0xefbd85)))
                        .child(line.clone()),
                );
            }
            activity = activity.child(lines);
        }
        content = content.child(activity);
        let notes = view.updates.notes.clone();
        let notes_open = view.updates.notes_open;
        let indicator_state = self.state.clone();
        let escape_state = self.state.clone();
        div()
            .id("app-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(move |event, _, cx| {
                if event.keystroke.key == "escape" {
                    let mut view = escape_state.view.lock().unwrap();
                    if view.updates.notes_open {
                        view.updates.notes_open = false;
                        drop(view);
                        cx.stop_propagation();
                        cx.refresh_windows();
                    }
                }
            })
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .child(
                div()
                    .flex_none()
                    .h(px(48.))
                    .px_5()
                    .flex()
                    .items_center()
                    .justify_between()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(gpui::img(self.brand_icon.clone()).size(px(28.)))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(app_title),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when_some(notes.as_ref(), |header, notes| {
                                header.child(
                                    button(
                                        "update-version-indicator",
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(div().size(px(5.)).rounded_full().bg(rgb(MINT)))
                                            .child(format!("v{}", notes.version)),
                                        true,
                                        false,
                                        move |_, cx| {
                                            indicator_state
                                                .view
                                                .lock()
                                                .unwrap()
                                                .updates
                                                .notes_open = true;
                                            cx.refresh_windows();
                                        },
                                    )
                                    .h(px(26.))
                                    .px_2()
                                    .text_size(px(10.))
                                    .text_color(rgb(MINT)),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .text_size(px(11.))
                                    .text_color(rgb(MUTED))
                                    .child(
                                        div().size(px(5.)).rounded_full().bg(rgb(if view.busy {
                                            MINT
                                        } else {
                                            0x758995
                                        })),
                                    )
                                    .child(phase),
                            )
                            .child(
                                button("minimize", "−", true, false, {
                                    let state = self.state.clone();
                                    move |window, _| hide_window(window, &state)
                                })
                                .h(px(26.))
                                .px_2()
                                .border_0()
                                .bg(rgb(BACKGROUND)),
                            )
                            .child(
                                button("close", "×", true, false, {
                                    let state = self.state.clone();
                                    move |window, _| hide_window(window, &state)
                                })
                                .h(px(26.))
                                .px_2()
                                .border_0()
                                .bg(rgb(BACKGROUND)),
                            ),
                    ),
            )
            .child(content)
            .when(notes_open, |root| {
                root.when_some(notes.as_ref(), |root, notes| {
                    root.child(release_notes_dialog(self.state.clone(), notes))
                })
            })
    }
}
pub(super) fn run(
    state: Arc<State>,
    capture: Sender<()>,
    start_hidden: bool,
) -> windows::core::Result<()> {
    let close_state = state.clone();
    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(move |cx| {
            close_state.closed.store(true, Ordering::Relaxed);
            cx.quit();
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(440.), px(730.)), cx);
        let result = cx.open_window(
            WindowOptions {
                show: false,
                focus: false,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(crate::session::current().label.into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_min_size: Some(size(px(400.), px(580.))),
                ..Default::default()
            },
            |window, cx| {
                let tray = match crate::tray::Tray::new(state.clone(), capture.clone()) {
                    Ok(tray) => { state.log("Snip2Phone is running in the notification area. Click its icon to open; right-click for Capture, Stop or Quit."); Some(tray) },
                    Err(error) => { state.log(format!("Could not create tray icon: {error}. Keeping the window accessible.")); None },
                };
                if !start_hidden || tray.is_none() { show_window(window); }
                let close_state = state.clone();
                window.on_window_should_close(cx, move |window, _| {
                    if close_state.closed.load(Ordering::Relaxed) { true }
                    else { hide_window(window, &close_state); false }
                });
                let capture_state = state.clone();
                window
                    .spawn(cx, async move |cx| {
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(150))
                                .await;
                            if cx
                                .update(|window, _| {
                                    if capture_state.closed.load(Ordering::Relaxed) {
                                        window.remove_window();
                                        return;
                                    }
                                    if capture_state.show_window.swap(false, Ordering::Relaxed) { show_window(window); }
                                    let visibility = capture_state.view.lock().unwrap().capture_visibility;
                                    match visibility {
                                        CaptureVisibility::MinimizeRequested => {
                                            if let Some(handle) = native_handle(window) {
                                                unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(handle, windows::Win32::UI::WindowsAndMessaging::SW_HIDE); }
                                            } else { window.minimize_window(); }
                                            capture_state.view.lock().unwrap().capture_visibility = CaptureVisibility::Minimized;
                                        }
                                        CaptureVisibility::RestoreRequested => {
                                            show_window(window);
                                            capture_state.view.lock().unwrap().capture_visibility = CaptureVisibility::Visible;
                                        }
                                        _ => {}
                                    }
                                    window.refresh();
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                cx.new(|_| ShareWindow {
                    state: state.clone(),
                    capture,
                    activity: ScrollHandle::new(),
                    log_revision: u64::MAX,
                    activity_open: false,
                    _tray: tray,
                    brand_icon: Arc::new(gpui::Image::from_bytes(
                        gpui::ImageFormat::Png,
                        include_bytes!("../../assets/snip2phone.png").to_vec(),
                    )),
                })
            },
        );
        if let Err(error) = result {
            state.log(format!("Could not open the GPUI window: {error}"));
            state.closed.store(true, Ordering::Relaxed);
            cx.quit();
        }

    });
    Ok(())
}
