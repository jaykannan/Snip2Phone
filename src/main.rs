#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ui;
#[cfg(target_os = "linux")]
use std::process::Command;
#[cfg(target_os = "windows")]
mod windows_hotspot;

use axum::{
    Router,
    extract::{Request, State},
    http::header,
    middleware::{self, Next},
    response::{Html, Redirect},
    routing::get,
};
use image::ImageFormat;
use qrcode::QrCode;
#[cfg(any(target_os = "linux", test))]
use rand::{Rng, distr::Alphanumeric};
use rdev::{Event, EventType, Key, listen};
use std::{
    fs,
    io::Cursor,
    net::SocketAddr,
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tokio::sync::oneshot;

#[derive(Clone)]
struct Share {
    bytes: Arc<Vec<u8>>,
    mime: &'static str,
    portal_url: String,
    ui: Arc<ui::State>,
    stop: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

fn wifi_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(':', "\\:")
        .replace('"', "\\\"")
}

fn wifi_payload(ssid: &str, password: &str) -> String {
    format!(
        "WIFI:T:WPA;S:{};P:{};;",
        wifi_escape(ssid),
        wifi_escape(password)
    )
}

#[cfg(any(target_os = "linux", test))]
fn random_token(len: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

async fn home(State(_share): State<Share>) -> Html<String> {
    Html("<!doctype html><html><head><meta name=viewport content=\"width=device-width,initial-scale=1\"><meta charset=utf-8><title>Snip2Phone</title><style>body{font:17px system-ui;max-width:760px;margin:2rem auto;padding:0 1rem;background:#10151d;color:#f5f7fa}img{max-width:100%;height:auto;border-radius:12px}a{display:inline-block;padding:14px 22px;background:#29b6a6;color:#001d19;border-radius:10px;text-decoration:none;font-weight:700;margin:1rem 0}</style></head><body><h1>Your clipped image</h1><img src=\"/image\" alt=\"Captured screenshot\"><br><a href=\"/download\" download=\"snip2phone.png\">Download image</a><p>Sharing ends automatically after downloading.</p></body></html>".to_string())
}

async fn request_log(
    State(ui): State<Arc<ui::State>>,
    request: Request,
    next: Next,
) -> axum::response::Response {
    let event = match request.uri().path() {
        "/image" => "Image preview requested",
        "/download" => "PNG download requested",
        "/generate_204" | "/gen_204" | "/connectivitycheck/generate_204" => {
            "Android captive-portal HTTP probe received"
        }
        "/hotspot-detect.html" | "/library/test/success.html" => {
            "Apple captive-portal HTTP probe received"
        }
        "/connecttest.txt" | "/ncsi.txt" => "Windows connectivity HTTP probe received",
        _ => "Image landing page requested",
    };
    let response = next.run(request).await;
    ui.log(format!("{event} — HTTP {}", response.status().as_u16()));
    response
}

async fn portal_probe(State(share): State<Share>) -> Redirect {
    Redirect::temporary(&share.portal_url)
}

fn share_router(share: Share) -> Router {
    let log = share.ui.clone();
    Router::new()
        .route("/", get(home))
        .route("/image", get(image))
        .route("/download", get(download))
        .route("/generate_204", get(portal_probe))
        .route("/gen_204", get(portal_probe))
        .route("/connectivitycheck/generate_204", get(portal_probe))
        .route("/hotspot-detect.html", get(portal_probe))
        .route("/library/test/success.html", get(portal_probe))
        .route("/connecttest.txt", get(portal_probe))
        .route("/ncsi.txt", get(portal_probe))
        .fallback(home)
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
    share.ui.view.lock().unwrap().status = "Download requested. Stopping in 3 seconds…".into();
    let bytes = share.bytes.as_ref().clone();
    let stop = share.stop.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        if let Some(tx) = stop.lock().unwrap().take() {
            let _ = tx.send(());
        }
    });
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

struct Hotspot {
    ssid: String,
    password: String,
    address: std::net::Ipv4Addr,
    #[cfg(target_os = "windows")]
    session: windows_hotspot::Session,
}

impl Drop for Hotspot {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        self.session.stop();
        #[cfg(not(target_os = "windows"))]
        stop_hotspot(&self.ssid);
    }
}

fn start_hotspot(ui: &ui::Ui) -> Result<Hotspot, String> {
    #[cfg(not(windows))]
    let _ = ui;
    #[cfg(target_os = "linux")]
    {
        let listing = Command::new("nmcli")
            .args(["-t", "-f", "DEVICE,TYPE,STATE", "device"])
            .output()
            .map_err(|e| format!("NetworkManager/nmcli is required: {e}"))?;
        let text = String::from_utf8_lossy(&listing.stdout);
        let iface = text
            .lines()
            .find_map(|line| {
                let mut p = line.split(':');
                let d = p.next()?;
                let ty = p.next()?;
                let st = p.next()?;
                (ty == "wifi" && st == "connected").then(|| d.to_owned())
            })
            .or_else(|| {
                text.lines().find_map(|line| {
                    let mut p = line.split(':');
                    let d = p.next()?;
                    let ty = p.next()?;
                    (ty == "wifi").then(|| d.to_owned())
                })
            })
            .ok_or("No Wi-Fi adapter found")?;
        let ssid = format!("Snip2Phone-{}", random_token(4));
        let password = random_token(14);
        let add = Command::new("nmcli")
            .args([
                "connection",
                "add",
                "type",
                "wifi",
                "ifname",
                &iface,
                "con-name",
                &ssid,
                "autoconnect",
                "no",
                "ssid",
                &ssid,
                "wifi.mode",
                "ap",
                "wifi-sec.key-mgmt",
                "wpa-psk",
                "wifi-sec.psk",
                &password,
                "ipv4.method",
                "shared",
                "ipv6.method",
                "ignore",
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if !add.status.success() {
            return Err(format!(
                "Could not create unique hotspot profile: {}",
                String::from_utf8_lossy(&add.stderr).trim()
            ));
        }
        let up = Command::new("nmcli")
            .args(["connection", "up", "id", &ssid])
            .output()
            .map_err(|e| e.to_string())?;
        if !up.status.success() {
            let _ = Command::new("nmcli")
                .args(["connection", "delete", "id", &ssid])
                .output();
            return Err(format!(
                "Could not activate hotspot: {}",
                String::from_utf8_lossy(&up.stderr).trim()
            ));
        }
        return Ok(Hotspot {
            ssid,
            password,
            address: "10.42.0.1".parse().unwrap(),
        });
    }
    #[cfg(target_os = "windows")]
    {
        return windows_hotspot::start(ui);
    }
    #[cfg(target_os = "macos")]
    {
        return Err(
            "macOS hotspot adapter is not implemented yet. See docs/PLATFORM_SUPPORT.md.".into(),
        );
    }
    #[allow(unreachable_code)]
    Err("Unsupported platform".into())
}

#[cfg(not(target_os = "windows"))]
fn stop_hotspot(profile: &str) {
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("nmcli")
            .args(["connection", "down", "id", profile])
            .output();
        let _ = Command::new("nmcli")
            .args(["connection", "delete", "id", profile])
            .output();
    }
    #[cfg(not(target_os = "linux"))]
    let _ = profile;
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        eprintln!("Console shutdown handler unavailable: {error}");
        std::future::pending::<()>().await;
    }
}

async fn serve(
    bytes: Vec<u8>,
    mime: &'static str,
    hotspot: Hotspot,
    cancel_tx: oneshot::Sender<()>,
    cancel: oneshot::Receiver<()>,
    ui: &ui::Ui,
) {
    let code = wifi_payload(&hotspot.ssid, &hotspot.password);
    let stop = Arc::new(Mutex::new(Some(cancel_tx)));
    let addr = SocketAddr::from((hotspot.address, 8080));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(v) => v,
        Err(e) => {
            ui.status(format!("Could not bind local server: {e}"), false);
            eprintln!("Could not bind local server: {e}");
            return;
        }
    };
    let listener80 = match tokio::net::TcpListener::bind((hotspot.address, 80)).await {
        Ok(listener) => {
            ui.state.log("HTTP portal listener ready on port 80.");
            Some(listener)
        }
        Err(error) => {
            ui.state
                .log(format!("Port 80 unavailable: {error}. Using port 8080."));
            None
        }
    };
    let portal_url = if listener80.is_some() {
        format!("http://{}/", hotspot.address)
    } else {
        format!("http://{}:8080/", hotspot.address)
    };
    ui.state.log(format!("Image server ready at {portal_url}"));
    ui.state.log("Internet sharing uses Windows ICS. Automatic captive pop-up requires the network to route the phone's discovery probes here.");
    #[cfg(windows)]
    let _firewall = windows_hotspot::FirewallRule::open(hotspot.address, ui.state.clone());
    let app = share_router(Share {
        bytes: Arc::new(bytes),
        mime,
        portal_url: portal_url.clone(),
        stop: stop.clone(),
        ui: ui.state.clone(),
    });
    let secondary_app = app.clone();
    let secondary = async move {
        match listener80 {
            Some(listener) => axum::serve(listener, secondary_app).await,
            None => std::future::pending::<std::io::Result<()>>().await,
        }
    };
    let monitor = async {
        #[cfg(windows)]
        hotspot.session.monitor().await;
        #[cfg(not(windows))]
        std::future::pending::<()>().await;
    };
    match QrCode::new(code.as_bytes()) {
        Ok(qr) => ui.ready(&hotspot.ssid, portal_url, qr),
        Err(error) => {
            ui.status(format!("Could not create Wi-Fi QR: {error}"), false);
            return;
        }
    }
    tokio::select! {
        result = axum::serve(listener,app) => {
            if let Err(error) = result {
                ui.status(format!("Sharing failed: {error}"), false);
                return;
            }
        },
        result = secondary => {
            if let Err(error) = result { ui.status(format!("Portal listener failed: {error}"), false); return; }
        },
        _ = monitor => {},
        _ = cancel => {},
        _ = shutdown_signal() => {},
        _ = ui.cancelled() => {},
    }
    ui.status("Stopping sharing…", true);
    drop(hotspot);
    ui.status("Sharing stopped. Ready for another capture.", false);
    println!("Sharing stopped.");
}

#[cfg(feature = "native-capture")]
fn capture_primary() -> Result<Vec<u8>, String> {
    let monitors = xcap::Monitor::all().map_err(|e| format!("Screen capture failed: {e}"))?;
    let monitor = monitors
        .iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .or_else(|| monitors.first())
        .ok_or("No display monitor found")?;
    let captured = monitor
        .capture_image()
        .map_err(|e| format!("Screen capture failed: {e}"))?;
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(captured)
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png.into_inner())
}

#[cfg(not(feature = "native-capture"))]
fn capture_primary() -> Result<Vec<u8>, String> {
    Err("Rebuild with --features native-capture to enable screen capture".into())
}

fn hotkey_loop(tx: std::sync::mpsc::Sender<()>) {
    let ctrl = Arc::new(Mutex::new(false));
    let shift = Arc::new(Mutex::new(false));
    let ctrl_cb = ctrl.clone();
    let shift_cb = shift.clone();
    let _ = listen(move |event: Event| match event.event_type {
        EventType::KeyPress(Key::ControlLeft | Key::ControlRight) => {
            *ctrl_cb.lock().unwrap() = true
        }
        EventType::KeyRelease(Key::ControlLeft | Key::ControlRight) => {
            *ctrl_cb.lock().unwrap() = false
        }
        EventType::KeyPress(Key::ShiftLeft | Key::ShiftRight) => *shift_cb.lock().unwrap() = true,
        EventType::KeyRelease(Key::ShiftLeft | Key::ShiftRight) => {
            *shift_cb.lock().unwrap() = false
        }
        EventType::KeyPress(Key::KeyS) if *ctrl_cb.lock().unwrap() && *shift_cb.lock().unwrap() => {
            let _ = tx.send(());
        }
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
            "Snip2Phone\nUsage: snip2phone [--image path]\nDefault hotkey: Ctrl+Shift+S. Captures the primary display.\nUse --image to share a saved PNG/JPEG."
        );
        return;
    }
    let (hotkey_tx, hotkey_rx) = std::sync::mpsc::channel();
    let ui = ui::Ui::new(hotkey_tx.clone());
    ui.state.log(
        "Snip2Phone ready. Activity stays in memory; Wi-Fi passwords and QR payloads are excluded.",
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
        thread::spawn(move || hotkey_loop(hotkey_tx));
        println!("Snip2Phone hotkey listener started (Ctrl+Shift+S). Press Ctrl+C to exit.");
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
                    ui.status("Capturing primary display…", true);
                    match capture_primary() {
                        Ok(b) => b,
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
        ui.status("Starting Wi-Fi hotspot…", true);
        let hotspot = match start_hotspot(ui) {
            Ok(p) => p,
            Err(e) => {
                ui.status(format!("Could not start Wi-Fi hotspot: {e}"), false);
                eprintln!("Could not start Wi-Fi hotspot: {e}");
                return;
            }
        };
        if ui.closed() || ui.state.stop.load(std::sync::atomic::Ordering::Relaxed) {
            drop(hotspot);
            ui.status("Sharing cancelled.", false);
            if input.is_some() {
                return;
            }
            continue;
        }
        let (cancel_tx, cancel_rx) = oneshot::channel();
        serve(
            png.into_inner(),
            "image/png",
            hotspot,
            cancel_tx,
            cancel_rx,
            ui,
        )
        .await;
        if input.is_some() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emits_valid_wpa_qr_payload_for_generated_safe_values() {
        let payload = wifi_payload("Snip2Phone-Ab12", "mypass01234567");
        assert_eq!(payload, "WIFI:T:WPA;S:Snip2Phone-Ab12;P:mypass01234567;;");
        assert!(QrCode::new(payload.as_bytes()).is_ok());
    }
    #[test]
    fn random_tokens_have_requested_length_and_safe_charset() {
        let token = random_token(48);
        assert_eq!(token.len(), 48);
        assert!(token.chars().all(|c| c.is_ascii_alphanumeric()));
    }
    #[test]
    fn wifi_qr_fields_do_not_allow_delimiter_injection() {
        assert_eq!(
            wifi_payload("bad;S:evil", "p;T:nop"),
            r"WIFI:T:WPA;S:bad\;S\:evil;P:p\;T\:nop;;"
        );
    }
    #[test]
    fn generated_password_is_long_enough_for_wpa() {
        assert!(random_token(14).len() >= 8);
    }
    #[tokio::test]
    async fn captive_probes_redirect_to_the_image_page_and_log_without_query_data() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let ui = ui::State::new();
        let (tx, _rx) = oneshot::channel();
        let share = Share {
            bytes: Arc::new(vec![1, 2, 3]),
            mime: "image/png",
            portal_url: "http://192.168.137.1/".into(),
            ui: ui.clone(),
            stop: Arc::new(Mutex::new(Some(tx))),
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server =
            tokio::spawn(async move { axum::serve(listener, share_router(share)).await.unwrap() });
        for path in [
            "/generate_204",
            "/gen_204",
            "/hotspot-detect.html",
            "/library/test/success.html",
        ] {
            let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
            stream.write_all(format!("GET {path}?secret=excluded HTTP/1.1\r\nHost: captive.example\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).await.unwrap();
            assert!(response.starts_with("HTTP/1.1 307"), "{response}");
            assert!(
                response
                    .to_lowercase()
                    .contains("location: http://192.168.137.1/")
            );
        }
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: portal.example\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut page = String::new();
        stream.read_to_string(&mut page).await.unwrap();
        assert!(page.contains("Your clipped image") && page.contains("/download"));
        let log = ui
            .view
            .lock()
            .unwrap()
            .logs
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        assert!(log.contains("Android captive-portal HTTP probe"));
        assert!(log.contains("Apple captive-portal HTTP probe"));
        assert!(!log.contains("secret") && !log.contains("excluded"));
        server.abort();
    }
}
