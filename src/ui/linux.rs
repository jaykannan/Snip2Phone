use super::{CaptureMode, State};
use gtk::{Orientation, prelude::*};
use libayatana_appindicator::{AppIndicator, AppIndicatorStatus};
use std::{
    sync::{Arc, atomic::Ordering, mpsc::Sender},
    time::Duration,
};

fn qr_pixbuf(qr: &qrcode::QrCode) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    use image::{ImageBuffer, ImageFormat, Luma};
    use std::io::Cursor;
    let border = 4u32;
    let scale = 5u32;
    let side = (qr.width() as u32 + border * 2) * scale;
    let mut image = ImageBuffer::from_pixel(side, side, Luma([255u8]));
    for y in 0..qr.width() {
        for x in 0..qr.width() {
            if qr[(x, y)] == qrcode::Color::Dark {
                for py in 0..scale {
                    for px in 0..scale {
                        image.put_pixel(
                            (x as u32 + border) * scale + px,
                            (y as u32 + border) * scale + py,
                            Luma([0]),
                        );
                    }
                }
            }
        }
    }
    let mut bytes = Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(image)
        .write_to(&mut bytes, ImageFormat::Png)
        .ok()?;
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    loader.write(bytes.get_ref()).ok()?;
    loader.close().ok()?;
    loader.pixbuf()
}

fn settings_folder(state: &Arc<State>, parent: &gtk::Window) {
    let dialog = gtk::FileChooserDialog::with_buttons(
        Some("Choose a synced folder"),
        Some(parent),
        gtk::FileChooserAction::SelectFolder,
        &[
            ("Cancel", gtk::ResponseType::Cancel),
            ("Choose", gtk::ResponseType::Accept),
        ],
    );
    if let (gtk::ResponseType::Accept, Some(path)) = (dialog.run(), dialog.filename()) {
        state.update_cloud_settings(|settings| settings.folder = Some(path));
    }
    dialog.close();
}

pub(super) fn run(
    state: Arc<State>,
    capture: Sender<()>,
    start_hidden: bool,
) -> Result<(), String> {
    gtk::init().map_err(|error| format!("GTK could not connect to the desktop: {error}"))?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("Snip2Phone");
    window.set_default_size(570, 760);
    window.set_position(gtk::WindowPosition::Center);
    window.set_border_width(18);
    window.set_icon_name(Some("camera-photo"));

    let root = gtk::Box::new(Orientation::Vertical, 12);
    let title = gtk::Label::new(Some("Snip2Phone  ·  Capture. Scan. Share."));
    title.set_xalign(0.0);
    title.style_context().add_class("title-2");
    root.pack_start(&title, false, false, 0);
    let status = gtk::Label::new(Some("Ready. Press Ctrl+Alt+Print Screen or Capture."));
    status.set_xalign(0.0);
    status.set_line_wrap(true);
    root.pack_start(&status, false, false, 0);

    let capture_row = gtk::Box::new(Orientation::Horizontal, 8);
    let mode = gtk::ComboBoxText::new();
    mode.append(Some("screen"), "Screen under pointer");
    mode.append(Some("rectangle"), "Rectangle");
    mode.append(Some("window"), "Window");
    mode.set_active_id(Some("screen"));
    capture_row.pack_start(&mode, true, true, 0);
    let all_screens = gtk::CheckButton::with_label("All monitors");
    capture_row.pack_start(&all_screens, false, false, 0);
    let capture_button = gtk::Button::with_label("Capture now");
    capture_row.pack_start(&capture_button, false, false, 0);
    root.pack_start(&capture_row, false, false, 0);

    let shortcut_row = gtk::Box::new(Orientation::Horizontal, 8);
    let shortcut = gtk::Entry::new();
    shortcut.set_text(&state.linux_hotkey.lock().unwrap().label());
    shortcut.set_placeholder_text(Some("Ctrl+Alt+PrintScreen"));
    let save_shortcut = gtk::Button::with_label("Save shortcut");
    shortcut_row.pack_start(&gtk::Label::new(Some("Global shortcut")), false, false, 0);
    shortcut_row.pack_start(&shortcut, true, true, 0);
    shortcut_row.pack_start(&save_shortcut, false, false, 0);
    root.pack_start(&shortcut_row, false, false, 0);
    let startup = gtk::CheckButton::with_label("Start in the notification area at login");
    startup.set_active(crate::linux_startup::enabled().unwrap_or(false));
    root.pack_start(&startup, false, false, 0);

    let qr = gtk::Image::new();
    qr.set_pixel_size(240);
    root.pack_start(&qr, false, false, 0);
    let link = gtk::Label::new(Some("Capture an image to start local sharing."));
    link.set_xalign(0.5);
    link.set_selectable(true);
    link.set_line_wrap(true);
    root.pack_start(&link, false, false, 0);
    let link_row = gtk::Box::new(Orientation::Horizontal, 8);
    let ip_button = gtk::Button::with_label("Use IP QR");
    let copy_button = gtk::Button::with_label("Copy link");
    let stop_button = gtk::Button::with_label("Stop sharing");
    link_row.pack_start(&ip_button, false, false, 0);
    link_row.pack_start(&copy_button, false, false, 0);
    link_row.pack_start(&stop_button, false, false, 0);
    root.pack_start(&link_row, false, false, 0);

    let cloud_row = gtk::Box::new(Orientation::Horizontal, 8);
    let cloud_button = gtk::Button::with_label("Use synced-folder fallback");
    let folder_button = gtk::Button::with_label("Choose synced folder…");
    let show_saved = gtk::Button::with_label("Show saved screenshot");
    let confirm_cloud_opened = gtk::Button::with_label("I’ve opened the image on my phone");
    cloud_row.pack_start(&cloud_button, false, false, 0);
    cloud_row.pack_start(&folder_button, false, false, 0);
    cloud_row.pack_start(&show_saved, false, false, 0);
    cloud_row.pack_start(&confirm_cloud_opened, false, false, 0);
    root.pack_start(&cloud_row, false, false, 0);
    let cloud_link = gtk::Entry::new();
    cloud_link.set_placeholder_text(Some(
        "Paste the provider's HTTPS sharing link, then press Enter",
    ));
    root.pack_start(&cloud_link, false, false, 0);
    let folder_link = gtk::Entry::new();
    folder_link.set_placeholder_text(Some("Optional HTTPS sharing link for the synced folder"));
    if let Some(saved) = state
        .view
        .lock()
        .unwrap()
        .cloud_settings
        .folder_link
        .as_deref()
    {
        folder_link.set_text(saved);
    }
    root.pack_start(&folder_link, false, false, 0);
    let cleanup_row = gtk::Box::new(Orientation::Horizontal, 8);
    let delete_close = gtk::CheckButton::with_label("Delete opened copies on app close");
    let delete_timeout = gtk::CheckButton::with_label("Delete after timeout");
    let timeout = gtk::SpinButton::with_range(1.0, 1440.0, 1.0);
    timeout.set_value(15.0);
    cleanup_row.pack_start(&delete_close, false, false, 0);
    cleanup_row.pack_start(&delete_timeout, false, false, 0);
    cleanup_row.pack_start(&gtk::Label::new(Some("minutes")), false, false, 0);
    cleanup_row.pack_start(&timeout, false, false, 0);
    root.pack_start(&cleanup_row, false, false, 0);

    let activity_toggle = gtk::Expander::new(Some("Activity"));
    let activity = gtk::TextView::new();
    activity.set_editable(false);
    activity.set_cursor_visible(false);
    activity.set_wrap_mode(gtk::WrapMode::WordChar);
    let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.set_min_content_height(130);
    scroll.add(&activity);
    activity_toggle.add(&scroll);
    root.pack_start(&activity_toggle, true, true, 0);
    window.add(&root);

    let shortcut_state = state.clone();
    let shortcut_entry = shortcut.clone();
    save_shortcut.connect_clicked(move |_| {
        match crate::linux_hotkey::Hotkey::parse(&shortcut_entry.text()) {
            Ok(next) => match next.save() {
                Ok(()) => {
                    *shortcut_state.linux_hotkey.lock().unwrap() = next.clone();
                    shortcut_state.log(format!("Global shortcut changed to {}.", next.label()));
                    shortcut_state.view.lock().unwrap().status =
                        format!("Ready. Press {} or Capture.", next.label());
                }
                Err(error) => {
                    shortcut_state.view.lock().unwrap().status =
                        format!("Could not save shortcut: {error}")
                }
            },
            Err(error) => shortcut_state.view.lock().unwrap().status = error,
        }
    });
    let startup_state = state.clone();
    startup.connect_toggled(move |control| {
        let enabled = control.is_active();
        match crate::linux_startup::set_enabled(enabled) {
            Ok(()) => {
                let message = if enabled {
                    "Snip2Phone will start in the notification area at login."
                } else {
                    "Snip2Phone login startup is disabled."
                };
                startup_state.view.lock().unwrap().status = message.into();
                startup_state.log(message);
            }
            Err(error) => {
                startup_state.view.lock().unwrap().status =
                    format!("Could not update login startup: {error}")
            }
        }
    });
    let capture_mode_state = state.clone();
    mode.connect_changed(move |control| {
        let selected = match control.active_id().as_deref() {
            Some("rectangle") => CaptureMode::Rectangle,
            Some("window") => CaptureMode::Window,
            _ => CaptureMode::Screen,
        };
        capture_mode_state.view.lock().unwrap().capture_mode = selected;
    });
    let screens_state = state.clone();
    all_screens.connect_toggled(move |control| {
        screens_state.view.lock().unwrap().all_screens = control.is_active()
    });
    let sender = capture.clone();
    let capture_state = state.clone();
    capture_button.connect_clicked(move |_| capture_state.request_capture(&sender, None));
    let ip_state = state.clone();
    ip_button.connect_clicked(move |_| ip_state.view.lock().unwrap().use_ip_address = true);
    let clipboard_state = state.clone();
    copy_button.connect_clicked(move |_| {
        let clipboard =
            gtk::gdk::Display::default().and_then(|display| gtk::Clipboard::default(&display));
        if let Some(clipboard) = clipboard {
            let url = clipboard_state.view.lock().unwrap().url.clone();
            if !url.is_empty() {
                clipboard.set_text(&url);
            }
        }
    });
    let stop_state = state.clone();
    stop_button.connect_clicked(move |_| stop_state.stop.store(true, Ordering::Relaxed));
    let cloud_state = state.clone();
    cloud_button
        .connect_clicked(move |_| cloud_state.cloud_requested.store(true, Ordering::Relaxed));
    let folder_state = state.clone();
    let folder_parent = window.clone();
    folder_button.connect_clicked(move |_| settings_folder(&folder_state, &folder_parent));
    let show_state = state.clone();
    show_saved.connect_clicked(move |_| {
        let path = show_state.view.lock().unwrap().saved_path.clone();
        if let Some(path) = path {
            match std::process::Command::new("xdg-open").arg(&path).spawn() {
                Ok(_) => show_state.log("Opened the saved screenshot in the default image viewer."),
                Err(error) => {
                    show_state.view.lock().unwrap().cloud_message =
                        format!("Could not open saved image: {error}")
                }
            }
        }
    });
    let confirm_state = state.clone();
    confirm_cloud_opened.connect_clicked(move |_| confirm_state.mark_image_opened(true));
    let entry_state = state.clone();
    cloud_link
        .connect_activate(move |entry| entry_state.set_cloud_link(entry.text().to_string(), false));
    let folder_state = state.clone();
    folder_link.connect_activate(move |entry| {
        let text = entry.text().trim().to_string();
        if text.is_empty() {
            folder_state.update_cloud_settings(|settings| settings.folder_link = None);
        } else if let Ok(valid) = crate::cloud::validate_link(&text) {
            folder_state.update_cloud_settings(|settings| settings.folder_link = Some(valid));
        } else {
            folder_state.view.lock().unwrap().cloud_message =
                "Use a valid HTTPS folder-sharing URL.".into();
        }
    });
    let close_state = state.clone();
    delete_close.connect_toggled(move |check| {
        let value = check.is_active();
        close_state.update_cloud_settings(|settings| settings.delete_on_close = value);
    });
    let timeout_state = state.clone();
    delete_timeout.connect_toggled(move |check| {
        let value = check.is_active();
        timeout_state.update_cloud_settings(|settings| settings.delete_after_timeout = value);
    });
    let minutes_state = state.clone();
    timeout.connect_value_changed(move |spin| {
        let value = spin.value() as u64;
        minutes_state.update_cloud_settings(|settings| settings.timeout_minutes = value);
    });

    let mut indicator = AppIndicator::new("snip2phone", "camera-photo");
    indicator.set_status(AppIndicatorStatus::Active);
    let mut menu = gtk::Menu::new();
    let show = gtk::MenuItem::with_label("Open Snip2Phone");
    let quit = gtk::MenuItem::with_label("Quit");
    menu.append(&show);
    menu.append(&gtk::SeparatorMenuItem::new());
    menu.append(&quit);
    show.connect_activate({
        let window = window.clone();
        let show_state = state.clone();
        move |_| {
            show_state.window_visible.store(true, Ordering::Relaxed);
            window.show_all();
            window.present();
        }
    });
    let quit_state = state.clone();
    quit.connect_activate(move |_| {
        quit_state.closed.store(true, Ordering::Relaxed);
        quit_state.stop.store(true, Ordering::Relaxed);
        gtk::main_quit();
    });
    menu.show_all();
    indicator.set_menu(&mut menu);

    let closed_state = state.clone();
    window.connect_delete_event(move |window, _| {
        closed_state.window_visible.store(false, Ordering::Relaxed);
        window.hide();
        if closed_state.view.lock().unwrap().saved_path.is_some() {
            closed_state.log("Window hidden; sharing continues in the notification area.");
        }
        gtk::Inhibit(true)
    });
    let initial_state = state.clone();
    let timeout_window = window.clone();
    let mut previous_qr = String::new();
    gtk::glib::timeout_add_local(Duration::from_millis(200), move || {
        if initial_state.closed.load(Ordering::Relaxed) {
            gtk::main_quit();
            return gtk::glib::Continue(false);
        }
        let view = initial_state.view.lock().unwrap();
        status.set_text(&view.status);
        cloud_link.set_text(&view.cloud_message);
        folder_button.set_label(if view.cloud_settings.folder.is_some() {
            "Change synced folder…"
        } else {
            "Choose synced folder…"
        });
        show_saved.set_sensitive(view.saved_path.is_some());
        confirm_cloud_opened.set_sensitive(
            view.cloud_active && view.saved_path.is_some() && view.image_opened_at.is_none(),
        );
        link.set_text(if view.url.is_empty() {
            "Capture an image to start local sharing."
        } else {
            &view.url
        });
        let qr_url = if view.use_ip_address {
            view.ip_url.clone()
        } else {
            view.url.clone()
        };
        if qr_url != previous_qr {
            let selected_qr = if view.use_ip_address {
                view.ip_qr.as_ref()
            } else {
                view.qr.as_ref()
            };
            if let Some(current) = selected_qr {
                if let Some(pixbuf) = qr_pixbuf(current) {
                    qr.set_from_pixbuf(Some(&pixbuf));
                }
            } else {
                qr.clear();
            }
            previous_qr = qr_url;
        }
        let text = view.logs.iter().cloned().collect::<Vec<_>>().join("\n");
        activity.buffer().unwrap().set_text(&text);
        delete_close.set_active(view.cloud_settings.delete_on_close);
        delete_timeout.set_active(view.cloud_settings.delete_after_timeout);
        timeout.set_value(view.cloud_settings.timeout_minutes as f64);
        drop(view);
        if initial_state.capture_hiding.load(Ordering::Relaxed) {
            timeout_window.hide();
            initial_state.capture_hidden.store(true, Ordering::Relaxed);
        } else {
            initial_state.capture_hidden.store(false, Ordering::Relaxed);
            if initial_state.window_visible.load(Ordering::Relaxed) && !timeout_window.is_visible()
            {
                timeout_window.show_all();
            }
        }
        gtk::glib::Continue(true)
    });
    if !start_hidden {
        window.show_all();
    }
    gtk::main();
    state.closed.store(true, Ordering::Relaxed);
    Ok(())
}
