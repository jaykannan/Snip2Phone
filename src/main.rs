#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(all(windows, feature = "native-capture"))]
mod capture_selection;
mod cloud;
mod discovery;
#[cfg(target_os = "windows")]
mod firewall;
#[cfg(windows)]
mod hotkey;
#[cfg(target_os = "linux")]
mod linux_capture;
#[cfg(target_os = "linux")]
mod linux_hotkey;
#[cfg(target_os = "linux")]
mod linux_startup;
mod local_network;
mod screen_capture;
#[cfg(windows)]
mod startup;
#[cfg(windows)]
mod tray;
mod ui;
use axum::{
    Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::Html,
    routing::{get, post},
};
use image::ImageFormat;
#[cfg(not(windows))]
use rdev::{Event, EventType, Key, listen};
use std::{
    fs,
    io::Cursor,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    thread,
    time::Duration,
};
#[derive(Clone)]
struct Share {
    bytes: Arc<Vec<u8>>,
    mime: &'static str,
    confirmation: Arc<str>,
    network: local_network::LocalNetwork,
    ui: Arc<ui::State>,
}
fn confirmation_id() -> Arc<str> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!(
        "{:x}-{:x}-{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
    .into()
}

impl Share {
    fn observe_peer(&self, peer: SocketAddr) {
        let address = peer.ip().to_canonical();
        if address.is_loopback() || address == IpAddr::V4(self.network.address) {
            return;
        }
        let mut view = self.ui.view.lock().unwrap();
        if view.client_connected {
            return;
        }
        view.client_connected = true;
        view.status = "Device connected. Open the image and download it on your phone.".into();
        drop(view);
        let relation = match self.network.contains(address) {
            Some(true) => "on the same IPv4 subnet",
            Some(false) => "through a routed network",
            None => "with a reachable connection",
        };
        self.ui.log(format!(
            "Device {address} reached the image server {relation}."
        ));
    }
}
async fn home(State(share): State<Share>) -> Html<String> {
    let dimensions =
        image::ImageReader::with_format(Cursor::new(share.bytes.as_slice()), ImageFormat::Png)
            .into_dimensions()
            .ok();
    let details = match dimensions {
        Some((width, height)) => format!(
            "{width} × {height} px · {:.0} KB",
            share.bytes.len() as f64 / 1024.
        ),
        None => format!("{:.0} KB", share.bytes.len() as f64 / 1024.),
    };
    let settings = share.ui.view.lock().unwrap().cloud_settings.clone();
    let cleanup = if settings.delete_after_timeout {
        format!(
            "Automatic cleanup waits until the image is opened, then starts the {}-minute timer set on your computer. Save or share the image before that timer ends.",
            settings.timeout_minutes
        )
    } else {
        "Automatic timeout is off. The link remains available until sharing is stopped or the computer’s app closes.".into()
    };
    Html(
        include_str!("web/share.html")
            .replace("{{icon}}", include_str!("../assets/snip2phone.svg"))
            .replace("{{details}}", &details)
            .replace("{{cleanup}}", &cleanup)
            .replace("{{confirmation}}", &share.confirmation),
    )
}
async fn opened(
    State(share): State<Share>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> StatusCode {
    if headers
        .get("x-snip2phone-image")
        .and_then(|value| value.to_str().ok())
        != Some(share.confirmation.as_ref())
    {
        return StatusCode::BAD_REQUEST;
    }
    let address = peer.ip().to_canonical();
    if !address.is_loopback() && address != IpAddr::V4(share.network.address) {
        share.ui.mark_image_opened(false);
    }
    StatusCode::NO_CONTENT
}
async fn request_log(
    State(share): State<Share>,
    request: Request,
    next: Next,
) -> axum::response::Response {
    if let Some(ConnectInfo(peer)) = request.extensions().get::<ConnectInfo<SocketAddr>>() {
        share.observe_peer(*peer);
    }
    let event = match request.uri().path() {
        "/image" => "Image preview requested",
        "/download" => "PNG download requested",
        "/opened" => "Image-open confirmation received",
        _ => "Image landing page requested",
    };
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    share
        .ui
        .log(format!("{event} — HTTP {}", response.status().as_u16()));
    response
}
fn share_router(share: Share) -> Router {
    let log = share.clone();
    Router::new()
        .route("/", get(home))
        .route("/image", get(image))
        .route("/download", get(download))
        .route("/opened", post(opened))
        .with_state(share)
        .layer(middleware::from_fn_with_state(log, request_log))
}
async fn image(State(share): State<Share>) -> ([(header::HeaderName, &'static str); 1], Vec<u8>) {
    (
        [(header::CONTENT_TYPE, share.mime)],
        share.bytes.as_ref().clone(),
    )
}
async fn download(
    State(share): State<Share>,
) -> ([(header::HeaderName, &'static str); 2], Vec<u8>) {
    share.ui.log("Download requested. Sharing remains available for save/share actions until stopped or the post-open timeout expires.");
    let bytes = share.bytes.as_ref().clone();
    (
        [
            (header::CONTENT_TYPE, share.mime),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"snip2phone.png\"",
            ),
        ],
        bytes,
    )
}
async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        eprintln!("Console shutdown handler unavailable: {error}");
        std::future::pending::<()>().await;
    }
}
#[derive(PartialEq, Debug)]
enum SessionOutcome {
    Stopped,
    UseCloud,
}
async fn wait_for_expiry(ui: &ui::Ui) {
    loop {
        if ui.state.image_expired() {
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
async fn serve(
    bytes: Arc<Vec<u8>>,
    network: local_network::LocalNetwork,
    ui: &ui::Ui,
) -> SessionOutcome {
    let listener = match tokio::net::TcpListener::bind((network.address, 8080)).await {
        Ok(listener) => listener,
        Err(error) => {
            return if ui
                .offer_cloud(format!("Could not start the LAN server: {error}"))
                .await
            {
                SessionOutcome::UseCloud
            } else {
                SessionOutcome::Stopped
            };
        }
    };
    #[cfg(windows)]
    let _http_rule = firewall::FirewallRule::open(network.address, "8080", false, ui.state.clone());
    #[cfg(windows)]
    let mut mdns_rule =
        firewall::FirewallRule::open(network.address, "5353", true, ui.state.clone());
    let announcement = match discovery::Announcement::start(network.address, 8080).await {
        Ok(announcement) => Some(announcement),
        Err(error) => {
            ui.state.log(format!(
                "Friendly hostname unavailable: {error}. The IP address QR is available."
            ));
            #[cfg(windows)]
            drop(mdns_rule.take());
            None
        }
    };
    let ip_url = format!("http://{}:8080/", network.address);
    let url = announcement
        .as_ref()
        .map(|announcement| announcement.url(8080))
        .unwrap_or_else(|| ip_url.clone());
    ui.state.log(format!("LAN image server ready at {url}"));
    ui.state.log(format!("IP fallback: {ip_url}"));
    let app = share_router(Share {
        bytes,
        mime: "image/png",
        confirmation: confirmation_id(),
        network: network.clone(),
        ui: ui.state.clone(),
    });
    if let Err(error) = ui.ready(&network.label, url, ip_url) {
        ui.status(error, false);
        return SessionOutcome::Stopped;
    }
    let monitor = async {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let waiting = {
            let mut view = ui.state.view.lock().unwrap();
            if !view.client_connected {
                view.status =
                "Still waiting. Try the IP address QR, or choose the cloud-folder option below."
                    .into();
                true
            } else {
                false
            }
        };
        if waiting {
            ui.state.log("No device request yet. Check Wi-Fi and firewall access, try the IP QR, or explicitly choose cloud fallback.");
        }
        std::future::pending::<()>().await;
    };
    let names = async {
        if let Some(announcement) = &announcement {
            announcement.monitor(ui.state.clone(), 8080).await;
        }
        std::future::pending::<()>().await;
    };
    let outcome = tokio::select! {
        result = axum::serve(listener,app.into_make_service_with_connect_info::<SocketAddr>()) => {
            if let Err(error) = result { ui.status(format!("Sharing failed: {error}"), false); }
            SessionOutcome::Stopped
        },
        _ = monitor => SessionOutcome::Stopped,
        _ = names => SessionOutcome::Stopped,
        _ = shutdown_signal() => SessionOutcome::Stopped,
        _ = ui.cancelled() => SessionOutcome::Stopped,
        _ = ui.cloud_requested() => SessionOutcome::UseCloud,
        _ = wait_for_expiry(ui) => {
            ui.state.log("Screenshot timeout reached. The LAN image has been released.");
            SessionOutcome::Stopped
        },
    };
    ui.status("LAN sharing stopped.", false);
    outcome
}
async fn serve_cloud(bytes: &[u8], ui: &ui::Ui) {
    loop {
        ui.status("Saving a copy to the selected sync folder…", true);
        let settings = ui.state.view.lock().unwrap().cloud_settings.clone();
        match ui.state.saved_copies.save(bytes, &settings) {
            Ok(path) => {
                ui.state.log(format!(
                    "Saved {} to the chosen folder. The cloud client controls sync completion.",
                    cloud::filename(&path)
                ));
                {
                    let mut view = ui.state.view.lock().unwrap();
                    view.cloud_active = true;
                    view.saved_path = Some(path.clone());
                    view.status = format!(
                        "Saved {}. Wait for cloud sync, then open the shared link.",
                        cloud::filename(&path)
                    );
                    view.cloud_message = "Copy a sharing link for this image from the provider, then choose Paste image link. A connected folder link opens the folder.".into();
                }
                if let Some(link) = settings.folder_link {
                    ui.state.set_cloud_link(link, true);
                }
                let removed = async {
                    loop {
                        if ui.state.view.lock().unwrap().saved_path.is_none() {
                            return;
                        }
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                };
                tokio::select! { _=ui.cancelled()=>{}, _=shutdown_signal()=>{}, _=removed=>{} }
                ui.status(
                    "Cloud sharing stopped. Saved copies follow the cleanup options.",
                    false,
                );
                return;
            }
            Err(error) => {
                if !ui
                    .offer_cloud(format!("Could not save to the cloud folder: {error}"))
                    .await
                {
                    return;
                }
            }
        }
    }
}
async fn share_image(bytes: Arc<Vec<u8>>, ui: &ui::Ui) {
    if ui.closed() {
        return;
    }
    ui.status("Finding the existing local network…", true);
    let outcome = match local_network::discover() {
        Ok(network) => {
            ui.state.log(format!(
                "Using local network {} at {}.",
                network.label, network.address
            ));
            serve(bytes.clone(), network, ui).await
        }
        Err(error) => {
            if ui.offer_cloud(error).await {
                SessionOutcome::UseCloud
            } else {
                SessionOutcome::Stopped
            }
        }
    };
    if outcome == SessionOutcome::UseCloud
        && !ui.closed()
        && !ui.state.stop.load(std::sync::atomic::Ordering::Relaxed)
    {
        serve_cloud(&bytes, ui).await;
    }
}
fn capture_selected(
    mode: ui::CaptureMode,
    state: Arc<ui::State>,
    position: Option<(i32, i32)>,
    all_screens: bool,
) -> Result<Option<Vec<u8>>, String> {
    match mode {
        ui::CaptureMode::Screen => {
            #[cfg(feature = "native-capture")]
            {
                screen_capture::capture_screen(position, all_screens).map(Some)
            }
            #[cfg(not(feature = "native-capture"))]
            {
                let _ = (position, all_screens);
                Err("Rebuild with --features native-capture to enable screen capture".into())
            }
        }
        ui::CaptureMode::Rectangle | ui::CaptureMode::Window => {
            #[cfg(all(windows, feature = "native-capture"))]
            {
                capture_selection::capture(mode, state)
            }
            #[cfg(all(target_os = "linux", feature = "native-capture"))]
            {
                let _ = state;
                linux_capture::capture(mode)
            }
            #[cfg(not(any(
                all(windows, feature = "native-capture"),
                all(target_os = "linux", feature = "native-capture")
            )))]
            {
                let _ = state;
                Err(
                    "Rectangle and window selection require the Windows native-capture build"
                        .into(),
                )
            }
        }
    }
}
#[cfg(target_os = "linux")]
fn hotkey_loop(tx: std::sync::mpsc::Sender<()>, state: Arc<ui::State>) {
    let mut control_left = false;
    let mut control_right = false;
    let mut alt_left = false;
    let mut alt_right = false;
    let mut shift_left = false;
    let mut shift_right = false;
    let mut super_left = false;
    let mut super_right = false;
    let mut trigger_down = false;
    let mut mouse_position = None;
    let listener_state = state.clone();
    let result = listen(move |event: Event| match event.event_type {
        EventType::KeyPress(Key::ControlLeft) => control_left = true,
        EventType::KeyRelease(Key::ControlLeft) => control_left = false,
        EventType::KeyPress(Key::ControlRight) => control_right = true,
        EventType::KeyRelease(Key::ControlRight) => control_right = false,
        EventType::KeyPress(Key::Alt) => alt_left = true,
        EventType::KeyRelease(Key::Alt) => alt_left = false,
        EventType::KeyPress(Key::AltGr) => alt_right = true,
        EventType::KeyRelease(Key::AltGr) => alt_right = false,
        EventType::KeyPress(Key::ShiftLeft) => shift_left = true,
        EventType::KeyRelease(Key::ShiftLeft) => shift_left = false,
        EventType::KeyPress(Key::ShiftRight) => shift_right = true,
        EventType::KeyRelease(Key::ShiftRight) => shift_right = false,
        EventType::KeyPress(Key::MetaLeft) => super_left = true,
        EventType::KeyRelease(Key::MetaLeft) => super_left = false,
        EventType::KeyPress(Key::MetaRight) => super_right = true,
        EventType::KeyRelease(Key::MetaRight) => super_right = false,
        EventType::KeyPress(key) => {
            let shortcut = state.linux_hotkey.lock().unwrap().clone();
            if !trigger_down
                && shortcut.matches(
                    key,
                    control_left || control_right,
                    alt_left || alt_right,
                    shift_left || shift_right,
                    super_left || super_right,
                )
            {
                trigger_down = true;
                state.request_capture(&tx, mouse_position);
            }
        }
        EventType::KeyRelease(key) => {
            if state.linux_hotkey.lock().unwrap().matches_key(key) {
                trigger_down = false;
            }
        }
        EventType::MouseMove { x, y } => mouse_position = Some((x as i32, y as i32)),
        _ => {}
    });
    if let Err(error) = result {
        listener_state.log(format!(
            "Global shortcut listener is unavailable: {error:?}. Use Capture now in the app."
        ));
    }
}
#[cfg(all(not(windows), not(target_os = "linux")))]
fn hotkey_loop(tx: std::sync::mpsc::Sender<()>, state: Arc<ui::State>) {
    let mut control_left = false;
    let mut control_right = false;
    let mut alt_left = false;
    let mut alt_right = false;
    let mut print_screen_down = false;
    let mut mouse_position = None;
    let _ = listen(move |event: Event| match event.event_type {
        EventType::KeyPress(Key::ControlLeft) => control_left = true,
        EventType::KeyRelease(Key::ControlLeft) => control_left = false,
        EventType::KeyPress(Key::ControlRight) => control_right = true,
        EventType::KeyRelease(Key::ControlRight) => control_right = false,
        EventType::KeyPress(Key::Alt) => alt_left = true,
        EventType::KeyRelease(Key::Alt) => alt_left = false,
        EventType::KeyPress(Key::AltGr) => alt_right = true,
        EventType::KeyRelease(Key::AltGr) => alt_right = false,
        EventType::KeyPress(Key::PrintScreen) => {
            if !print_screen_down && (control_left || control_right) && (alt_left || alt_right) {
                state.request_capture(&tx, mouse_position);
            }
            print_screen_down = true;
        }
        EventType::KeyRelease(Key::PrintScreen) => print_screen_down = false,
        EventType::MouseMove { x, y } => mouse_position = Some((x as i32, y as i32)),
        _ => {}
    });
}
#[tokio::main]
async fn main() {
    #[cfg(windows)]
    unsafe {
        // Keep command-line output when launched from an existing console.
        let _ = windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
    let args: Vec<String> = std::env::args().collect();
    let input = args
        .windows(2)
        .find(|w| w[0] == "--image")
        .map(|w| PathBuf::from(&w[1]));
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Snip2Phone\nUsage: snip2phone [--image path] [--show] [--background]\nDefault hotkey: Ctrl+Alt+Print Screen. Uses the capture mode selected in the window.\nStarts in the Windows notification area. Use --show to open the window. Shares over your existing local network. Choose the cloud-folder option explicitly if LAN access fails. Use --image to share a saved PNG/JPEG."
        );
        return;
    }
    #[cfg(windows)]
    if input.is_none()
        && tray::open_existing(
            args.iter().any(|arg| arg == "--show") || !args.iter().any(|arg| arg == "--background"),
        )
    {
        return;
    }
    let (hotkey_tx, hotkey_rx) = std::sync::mpsc::channel();
    #[cfg(windows)]
    let start_hidden = !args.iter().any(|arg| arg == "--show")
        && (input.is_none() || args.iter().any(|arg| arg == "--background"));
    #[cfg(not(windows))]
    let start_hidden =
        args.iter().any(|arg| arg == "--background") && !args.iter().any(|arg| arg == "--show");
    let ui = ui::Ui::new(hotkey_tx.clone(), start_hidden);
    ui.state.log(
        "Snip2Phone ready. Activity stays in memory; Image contents and cloud links are excluded.",
    );
    run(input, hotkey_tx, hotkey_rx, &ui).await;
    ui.wait();
}
async fn run(
    input: Option<PathBuf>,
    hotkey_tx: std::sync::mpsc::Sender<()>,
    hotkey_rx: std::sync::mpsc::Receiver<()>,
    ui: &ui::Ui,
) {
    if input.is_none() {
        let state = ui.state.clone();
        thread::spawn(move || {
            #[cfg(windows)]
            hotkey::run(hotkey_tx, state);
            #[cfg(not(windows))]
            hotkey_loop(hotkey_tx, state);
        });
        println!("Snip2Phone hotkey listener started. Press Ctrl+C to exit.");
    }
    loop {
        if ui.closed() {
            return;
        }
        let bytes = if let Some(path) = &input {
            match fs::read(path) {
                Ok(b) => b,
                Err(e) => {
                    ui.status(format!("Could not read image: {e}"), false);
                    eprintln!("Could not read image: {e}");
                    return;
                }
            }
        } else {
            match hotkey_rx.recv_timeout(Duration::from_millis(300)) {
                Ok(()) => {
                    ui.reset_stop();
                    let (mode, all_screens, position) = {
                        let mut view = ui.state.view.lock().unwrap();
                        (
                            view.capture_mode,
                            view.all_screens,
                            view.capture_position
                                .take()
                                .or_else(screen_capture::cursor_position),
                        )
                    };
                    let instruction = match mode {
                        ui::CaptureMode::Screen => {
                            if all_screens {
                                "Capturing all screens…"
                            } else {
                                "Capturing the monitor under the mouse…"
                            }
                        }
                        ui::CaptureMode::Rectangle => {
                            "Drag a rectangle on the screen. Esc cancels."
                        }
                        ui::CaptureMode::Window => "Click the window to capture. Esc cancels.",
                    };
                    ui.status(instruction, true);
                    if let Err(error) = ui.prepare_capture().await {
                        ui.restore_after_capture();
                        ui.status(error, false);
                        continue;
                    }
                    let captured = capture_selected(mode, ui.state.clone(), position, all_screens);
                    ui.restore_after_capture();
                    // Ignore capture presses queued while the selector was open.
                    while hotkey_rx.try_recv().is_ok() {}
                    match captured {
                        Ok(Some(b)) => b,
                        Ok(None) => {
                            ui.status("Capture cancelled. Choose a mode and try again.", false);
                            continue;
                        }
                        Err(e) => {
                            ui.status(e.clone(), false);
                            eprintln!("{e}");
                            continue;
                        }
                    }
                }
                Err(_) => continue,
            }
        };
        ui.state.log(format!(
            "Image received ({} bytes). Encoding PNG…",
            bytes.len()
        ));
        let decoded = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(e) => {
                ui.status(format!("Image file is invalid: {e}"), false);
                eprintln!("Image file is invalid: {e}");
                return;
            }
        };
        let mut png = Cursor::new(Vec::new());
        if decoded.write_to(&mut png, ImageFormat::Png).is_err() {
            ui.status("Could not convert image to PNG", false);
            eprintln!("Could not convert image to PNG");
            return;
        }
        share_image(Arc::new(png.into_inner()), ui).await;
        if input.is_some() {
            break;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_network_client_can_open_and_download_the_image() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let ui = ui::State::new();
        ui.view.lock().unwrap().qr = Some(qrcode::QrCode::new(b"http://image.local/").unwrap());
        let share = Share {
            bytes: Arc::new(vec![137, 80, 78, 71]),
            mime: "image/png",
            confirmation: "test-session".into(),
            network: local_network::LocalNetwork {
                address: "192.168.4.20".parse().unwrap(),
                prefix: Some(23),
                label: "Existing Wi-Fi".into(),
            },
            ui: ui.clone(),
        };
        // Model a phone on the adjacent /24 within this actual /23 LAN.
        let app = share_router(share).layer(axum::Extension(ConnectInfo(
            "192.168.5.42:34567".parse::<SocketAddr>().unwrap(),
        )));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        for path in ["/", "/image", "/download"] {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream
                .write_all(
                    format!(
                        "GET {path} HTTP/1.1\r\nHost: image.local\r\nConnection: close\r\n\r\n"
                    )
                    .as_bytes(),
                )
                .await
                .unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).await.unwrap();
            assert!(response.starts_with(b"HTTP/1.1 200"));
            if path == "/" {
                assert!(String::from_utf8_lossy(&response).contains("Your screenshot is here."));
            } else {
                assert!(response.ends_with(&[137, 80, 78, 71]));
            }
        }
        assert!(
            ui.view.lock().unwrap().image_opened_at.is_none(),
            "GET requests alone cannot prove the image was displayed"
        );
        for (extra_header, expected) in
            [("", "400"), ("X-Snip2Phone-Image: test-session\r\n", "204")]
        {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream.write_all(format!("POST /opened HTTP/1.1\r\nHost: image.local\r\n{extra_header}Content-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
            let mut response = Vec::new();
            stream.read_to_end(&mut response).await.unwrap();
            assert!(
                String::from_utf8_lossy(&response).starts_with(&format!("HTTP/1.1 {expected}"))
            );
        }
        assert!(ui.view.lock().unwrap().image_opened_at.is_some());
        let view = ui.view.lock().unwrap();
        assert!(view.client_connected);
        assert!(
            view.logs
                .iter()
                .any(|line| line.contains("same IPv4 subnet"))
        );
        server.abort();
    }
    #[tokio::test]
    async fn local_browser_confirmation_does_not_count_as_a_phone_open() {
        let state = ui::State::new();
        state.view.lock().unwrap().qr = Some(qrcode::QrCode::new(b"http://image.local/").unwrap());
        let share = Share {
            bytes: Arc::new(Vec::new()),
            mime: "image/png",
            confirmation: "test-session".into(),
            ui: state.clone(),
            network: local_network::LocalNetwork {
                address: "192.168.4.20".parse().unwrap(),
                prefix: Some(24),
                label: "Test".into(),
            },
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-snip2phone-image", "test-session".parse().unwrap());
        for peer in [
            "127.0.0.1:1234",
            "192.168.4.20:1234",
            "[::ffff:192.168.4.20]:1234",
        ] {
            assert_eq!(
                opened(
                    State(share.clone()),
                    ConnectInfo(peer.parse().unwrap()),
                    headers.clone()
                )
                .await,
                StatusCode::NO_CONTENT
            );
            assert!(state.view.lock().unwrap().image_opened_at.is_none());
        }
        opened(
            State(share.clone()),
            ConnectInfo("192.168.4.42:1234".parse().unwrap()),
            headers.clone(),
        )
        .await;
        let first = state.view.lock().unwrap().image_opened_at;
        assert!(first.is_some());
        opened(
            State(share),
            ConnectInfo("192.168.4.42:1234".parse().unwrap()),
            headers,
        )
        .await;
        assert_eq!(state.view.lock().unwrap().image_opened_at, first);
    }

    #[test]
    fn host_checks_do_not_claim_a_phone_connected_and_routed_clients_remain_reachable() {
        let ui = ui::State::new();
        let share = Share {
            bytes: Arc::new(Vec::new()),
            mime: "image/png",
            confirmation: "test-session".into(),
            network: local_network::LocalNetwork {
                address: "192.168.4.20".parse().unwrap(),
                prefix: Some(24),
                label: "Test network".into(),
            },
            ui: ui.clone(),
        };
        share.observe_peer("127.0.0.1:1234".parse().unwrap());
        share.observe_peer("192.168.4.20:1234".parse().unwrap());
        assert!(!ui.view.lock().unwrap().client_connected);
        share.observe_peer("192.168.5.42:1234".parse().unwrap());
        let view = ui.view.lock().unwrap();
        assert!(view.client_connected);
        assert!(view.logs.iter().any(|line| line.contains("routed network")));
    }
}
