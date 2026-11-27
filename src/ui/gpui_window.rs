use super::{State, View};
use gpui::{
    App, Application, BorderStyle, Bounds, Context, Div, FontWeight, IntoElement, MouseButton,
    Render, ScrollHandle, Stateful, TitlebarOptions, Window, WindowBounds, WindowOptions, canvas,
    div, fill, point, prelude::*, px, quad, rgb, size,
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
}

fn button(
    id: &'static str,
    label: impl Into<String>,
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
        .child(label.into())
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
            .size(px(204.)),
        )
}

impl ShareWindow {
    fn tabs(&self, view: &View) -> impl IntoElement {
        let mut tabs = div().flex().gap_1().p_1().rounded_lg().bg(rgb(0x0e1318));
        for (id, label, page_mode) in [
            ("wifi-qr", "Join Wi-Fi", false),
            ("page-qr", "Open image", true),
        ] {
            let state = self.state.clone();
            let selected = view.page_mode == page_mode;
            tabs = tabs.child(
                div()
                    .id(id)
                    .flex_1()
                    .py_2()
                    .rounded_md()
                    .text_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .bg(rgb(if selected { 0x303d46 } else { 0x0e1318 }))
                    .text_color(rgb(if selected { TEXT } else { MUTED }))
                    .cursor_pointer()
                    .hover(|element| element.text_color(rgb(TEXT)))
                    .on_click(move |_, _, cx| {
                        state.view.lock().unwrap().page_mode = page_mode;
                        cx.refresh_windows();
                    })
                    .child(label),
            );
        }
        tabs
    }
}

impl Render for ShareWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.state.view.lock().unwrap();
        if self.log_revision != view.log_revision {
            self.activity.scroll_to_bottom();
            self.log_revision = view.log_revision;
        }
        let active = view.qr.is_some();
        let can_capture = !view.busy && !view.finished;
        let phase = if active {
            "Sharing"
        } else if view.busy {
            "Working"
        } else {
            "Ready"
        };
        let heading = if active {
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
        } else {
            controls = controls
                .child(
                    button(
                        "capture",
                        "Capture screen",
                        can_capture,
                        true,
                        move |_, _| {
                            let _ = capture.send(());
                        },
                    )
                    .flex_1(),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px_3()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child("Ctrl + Shift + S"),
                );
        }
        let displayed = if view.page_mode {
            &view.page_qr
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
            share_card = share_card.child(illustration()).child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(MUTED))
                    .child(if view.busy {
                        "Setting up your local connection"
                    } else {
                        "Capture your screen to begin"
                    }),
            );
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
                            .child(view.status.clone()),
                    ),
            )
            .child(share_card);
        if active {
            content = content.child(self.tabs(&view)).child(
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
                            .child(view.url.clone()),
                    ),
            );
        }
        content = content.child(controls);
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
        div()
            .size_full()
            .flex()
            .flex_col()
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
                            .child(div().size(px(9.)).rounded_sm().bg(rgb(MINT)))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Snip2Phone"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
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
                                button("minimize", "−", true, false, |window, _| {
                                    window.minimize_window()
                                })
                                .h(px(26.))
                                .px_2()
                                .border_0()
                                .bg(rgb(BACKGROUND)),
                            )
                            .child(
                                button("close", "×", true, false, |window, _| {
                                    window.remove_window()
                                })
                                .h(px(26.))
                                .px_2()
                                .border_0()
                                .bg(rgb(BACKGROUND)),
                            ),
                    ),
            )
            .child(content)
    }
}

pub(super) fn run(state: Arc<State>, capture: Sender<()>) -> windows::core::Result<()> {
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
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Snip2Phone".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_min_size: Some(size(px(400.), px(580.))),
                ..Default::default()
            },
            |window, cx| {
                window
                    .spawn(cx, async move |cx| {
                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(150))
                                .await;
                            if cx.update(|window, _| window.refresh()).is_err() {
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
                    activity_open: true,
                })
            },
        );
        if let Err(error) = result {
            state.log(format!("Could not open the GPUI window: {error}"));
            state.closed.store(true, Ordering::Relaxed);
            cx.quit();
        }
        cx.activate(true);
    });
    Ok(())
}
