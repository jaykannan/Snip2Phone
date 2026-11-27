use axum::{Router, extract::State, http::header, response::Html, routing::get};
use image::ImageFormat;
use qrcode::{QrCode, render::unicode};
use rand::{Rng, distr::Alphanumeric};
use rdev::{Event, EventType, Key, listen};
use std::{
    fs,
    io::Cursor,
    net::SocketAddr,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use tokio::sync::oneshot;

#[derive(Clone)]
struct Share {
    bytes: Arc<Vec<u8>>,
    mime: &'static str,
    stop: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

fn wifi_payload(ssid: &str, password: &str) -> String {
    format!(
        "WIFI:T:WPA;S:{};P:{};;",
        ssid.replace(['\\', ';', ',', ':', '"'], ""),
        password.replace(['\\', ';', ',', ':', '"'], "")
    )
}

fn random_token(len: usize) -> String {
    rand::rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

async fn home(State(_share): State<Share>) -> Html<String> {
    Html("<!doctype html><html><head><meta name=viewport content=\"width=device-width,initial-scale=1\"><meta charset=utf-8><title>Snip2Phone</title><style>body{font:17px system-ui;max-width:760px;margin:2rem auto;padding:0 1rem;background:#10151d;color:#f5f7fa}img{max-width:100%;height:auto;border-radius:12px}a{display:inline-block;padding:14px 22px;background:#29b6a6;color:#001d19;border-radius:10px;text-decoration:none;font-weight:700;margin:1rem 0}</style></head><body><h1>Your clipped image</h1><img src=\"/image\" alt=\"Captured screenshot\"><br><a href=\"/download\" download=\"snip2phone.png\">Download image</a><p>After downloading, the temporary hotspot will stop automatically.</p></body></html>".to_string())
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

fn start_hotspot() -> Result<(String, String), String> {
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
        return Ok((ssid, password));
    }
    #[cfg(target_os = "windows")]
    {
        return Err(
            "Windows hotspot adapter is not implemented yet. See docs/PLATFORM_SUPPORT.md.".into(),
        );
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

async fn serve(
    bytes: Vec<u8>,
    mime: &'static str,
    ssid: String,
    password: String,
    cancel_tx: oneshot::Sender<()>,
    cancel: oneshot::Receiver<()>,
) {
    let code = wifi_payload(&ssid, &password);
    if let Ok(qr) = QrCode::new(code.as_bytes()) {
        println!(
            "\nScan this Wi-Fi QR code:\n{}\nSSID: {}\nPassword: [REDACTED]\nPortal: http://10.42.0.1:8080/\nHotspot stops 3 seconds after download.\n",
            qr.render::<unicode::Dense1x2>().quiet_zone(false).build(),
            ssid
        );
    }
    let stop = Arc::new(Mutex::new(Some(cancel_tx)));
    let state = Share {
        bytes: Arc::new(bytes),
        mime,
        stop: stop.clone(),
    };
    let app = Router::new()
        .route("/", get(home))
        .route("/image", get(image))
        .route("/download", get(download))
        .with_state(state);
    let addr: SocketAddr = "0.0.0.0:8080".parse().unwrap();
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Could not bind local server: {e}");
            stop_hotspot(&ssid);
            return;
        }
    };
    tokio::select! { result=axum::serve(listener,app)=>{if let Err(e)=result{eprintln!("server error: {e}")}}, _=cancel=>{} }
    stop_hotspot(&ssid);
    println!("Sharing stopped; hotspot cancellation requested.");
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
    let args: Vec<String> = std::env::args().collect();
    let input = args
        .windows(2)
        .find(|w| w[0] == "--image")
        .map(|w| PathBuf::from(&w[1]));
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Snip2Phone\nUsage: snip2phone [--image path]\nDefault hotkey: Ctrl+Shift+S. Captures the primary display.\nUse --image to test a saved PNG/JPEG on Linux with NetworkManager."
        );
        return;
    }
    let (hotkey_tx, hotkey_rx) = std::sync::mpsc::channel();
    if input.is_none() {
        thread::spawn(move || hotkey_loop(hotkey_tx));
        println!("Snip2Phone hotkey listener started (Ctrl+Shift+S). Press Ctrl+C to exit.");
    }
    loop {
        let bytes = if let Some(path) = &input {
            match fs::read(path) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("Could not read image: {e}");
                    return;
                }
            }
        } else {
            match hotkey_rx.recv_timeout(Duration::from_millis(300)) {
                Ok(()) => match capture_primary() {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("{e}");
                        continue;
                    }
                },
                Err(_) => continue,
            }
        };
        let decoded = match image::load_from_memory(&bytes) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("Image file is invalid: {e}");
                return;
            }
        };
        let mut png = Cursor::new(Vec::new());
        if decoded.write_to(&mut png, ImageFormat::Png).is_err() {
            eprintln!("Could not convert image to PNG");
            return;
        }
        let (ssid, password) = match start_hotspot() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Could not start Wi-Fi hotspot: {e}");
                return;
            }
        };
        let (cancel_tx, cancel_rx) = oneshot::channel();
        serve(
            png.into_inner(),
            "image/png",
            ssid,
            password,
            cancel_tx,
            cancel_rx,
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
            "WIFI:T:WPA;S:badSevil;P:pTnop;;"
        );
    }
    #[test]
    fn generated_password_is_long_enough_for_wpa() {
        assert!(random_token(14).len() >= 8);
    }
}
