//! Phone-to-PC writes: streamed, bounded, unique names, and never auto-cleaned.
use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::io::AsyncWriteExt;

pub(crate) const MAX_FILE: usize = 512 * 1024 * 1024;
const MAX_TEXT: usize = 1024 * 1024;

#[cfg(windows)]
fn known_folder(id: &windows::core::GUID) -> Result<PathBuf, String> {
    use windows::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath},
    };
    unsafe {
        let pointer =
            SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None).map_err(|e| e.to_string())?;
        let path = pointer.to_string();
        CoTaskMemFree(Some(pointer.0.cast()));
        path.map(PathBuf::from).map_err(|e| e.to_string())
    }
}
fn default_folder(tool_mode: bool) -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Screenshots,
        };
        static FOLDERS: std::sync::OnceLock<[Result<PathBuf, String>; 2]> =
            std::sync::OnceLock::new();
        FOLDERS.get_or_init(|| {
            [
                known_folder(&FOLDERID_Downloads).or_else(|_| {
                    std::env::var_os("USERPROFILE")
                        .map(|p| PathBuf::from(p).join("Downloads"))
                        .ok_or("Downloads folder unavailable".into())
                }),
                known_folder(&FOLDERID_Screenshots)
                    .or_else(|_| known_folder(&FOLDERID_Pictures).map(|p| p.join("Screenshots"))),
            ]
        })[usize::from(tool_mode)]
        .clone()
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME").ok_or("Home folder unavailable")?;
        Ok(PathBuf::from(home).join(if tool_mode {
            "Pictures/Screenshots"
        } else {
            "Downloads"
        }))
    }
}
pub(crate) fn destination(
    settings: &crate::cloud::Settings,
    tool_mode: bool,
) -> Result<PathBuf, String> {
    let selected = if tool_mode {
        &settings.receive_tool_folder
    } else {
        &settings.receive_snip_folder
    };
    let path = selected
        .clone()
        .map(Ok)
        .unwrap_or_else(|| default_folder(tool_mode))?;
    if !path.is_absolute() {
        return Err("Choose an absolute receive folder on the computer".into());
    }
    Ok(path)
}

fn authorized(headers: &HeaderMap, token: &str) -> bool {
    if headers
        .get("x-snip2phone-upload")
        .and_then(|h| h.to_str().ok())
        != Some(token)
    {
        return false;
    }
    if headers
        .get("sec-fetch-site")
        .is_some_and(|h| h == "cross-site")
    {
        return false;
    }
    if let Some(origin) = headers.get("origin") {
        let Some(host) = headers.get("host").and_then(|h| h.to_str().ok()) else {
            return false;
        };
        let Ok(origin) = origin.to_str() else {
            return false;
        };
        let Ok(origin) = url::Url::parse(origin) else {
            return false;
        };
        let Ok(expected) = url::Url::parse(&format!("http://{host}")) else {
            return false;
        };
        if origin.origin() != expected.origin() {
            return false;
        }
    }
    true
}
fn known_host(share: &crate::Share, headers: &HeaderMap) -> bool {
    let Some(host) = headers.get("host").and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Ok(url) = url::Url::parse(&format!("http://{host}")) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == share.network.address.to_string()
    {
        return true;
    }
    let view = share.ui.view.lock().unwrap();
    url::Url::parse(&view.url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|expected| {
            host.trim_end_matches('.')
                .eq_ignore_ascii_case(expected.trim_end_matches('.'))
        })
}
fn safe_name(original: &str, mime: &str, text: bool) -> Result<String, String> {
    let base = original.rsplit(['/', '\\']).next().unwrap_or("");
    let path = Path::new(base);
    let extension = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let allowed = [
        "png", "jpg", "jpeg", "gif", "webp", "avif", "heic", "heif", "bmp", "tif", "tiff", "ico",
        "svg", "mp4", "mov", "m4v", "webm", "mkv", "3gp", "3g2", "avi",
    ];
    let extension = if text {
        "txt".into()
    } else if mime.starts_with("image/")
        || mime.starts_with("video/")
        || ((mime == "application/octet-stream" || mime == "application/mp4")
            && allowed.contains(&extension.as_str()))
    {
        if allowed.contains(&extension.as_str()) {
            extension
        } else {
            match mime {
                "image/jpeg" => "jpg",
                "image/png" => "png",
                "video/mp4" => "mp4",
                "video/quicktime" => "mov",
                "video/webm" => "webm",
                _ if mime.starts_with("image/") => "image",
                _ => "video",
            }
            .into()
        }
    } else {
        return Err("Choose an image or video file".into());
    };
    let stem: String = path
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("upload")
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    Ok(format!(
        "{}.{}",
        if stem.is_empty() { "upload" } else { &stem },
        extension
    ))
}

#[derive(Serialize)]
struct Receipt {
    name: String,
    bytes: u64,
}
fn failure(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

pub(crate) async fn upload(State(share): State<crate::Share>, request: Request) -> Response {
    receive(share, request, false).await
}
pub(crate) async fn text(State(share): State<crate::Share>, request: Request) -> Response {
    receive(share, request, true).await
}

async fn receive(share: crate::Share, request: Request, text: bool) -> Response {
    if !share.active.load(std::sync::atomic::Ordering::Relaxed) {
        return failure(StatusCode::GONE, "Sharing stopped on the computer");
    }
    if !known_host(&share, request.headers()) || !authorized(request.headers(), &share.confirmation)
    {
        return failure(
            StatusCode::FORBIDDEN,
            "Refresh this page or open the current QR link, then try again",
        );
    }
    let Ok(_permit) = share.ui.incoming_uploads.clone().try_acquire_owned() else {
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            "Two transfers are already running. Please try again shortly",
        );
    };
    let limit = if text { MAX_TEXT } else { MAX_FILE };
    if request
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|n| n > limit as u64)
    {
        return failure(
            StatusCode::PAYLOAD_TOO_LARGE,
            if text {
                "Text limit is 1 MB"
            } else {
                "File limit is 512 MB"
            },
        );
    }
    let encoded_name = request
        .headers()
        .get("x-snip2phone-filename")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("upload");
    if encoded_name.len() > 4096 {
        return failure(StatusCode::BAD_REQUEST, "Filename is too long");
    }
    let name = if text {
        "phone-note.txt".into()
    } else {
        url::form_urlencoded::parse(format!("name={encoded_name}").as_bytes())
            .next()
            .map(|(_, value)| value.into_owned())
            .unwrap_or("upload".into())
    };
    let mime = request
        .headers()
        .get("content-type")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("application/octet-stream")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let name = match safe_name(&name, &mime, text) {
        Ok(name) => name,
        Err(error) => return failure(StatusCode::UNSUPPORTED_MEDIA_TYPE, &error),
    };
    let settings = share.ui.view.lock().unwrap().cloud_settings.clone();
    let folder = match destination(&settings, share.tool_mode) {
        Ok(folder) => folder,
        Err(error) => {
            share.ui.view.lock().unwrap().incoming_message = error;
            return failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Choose a receive folder in the computer app",
            );
        }
    };
    let cancelled = async {
        loop {
            if !share.active.load(std::sync::atomic::Ordering::Relaxed)
                || share.ui.closed.load(std::sync::atomic::Ordering::Relaxed)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let result = tokio::select! {
        result = tokio::time::timeout(Duration::from_secs(10 * 60), save(request, folder, name, limit, text, share.active.clone())) => result,
        _ = cancelled => return failure(StatusCode::GONE, "Sharing stopped on the computer"),
    };
    match result {
        Ok(Ok((path, size))) => {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            {
                let mut view = share.ui.view.lock().unwrap();
                view.incoming_message = format!("Received {name} · {size} bytes");
                view.last_received = Some(path);
            }
            share.ui.log(format!(
                "Phone transfer saved: {name} ({size} bytes). Received files are retained."
            ));
            (StatusCode::CREATED, Json(Receipt { name, bytes: size })).into_response()
        }
        Ok(Err((status, error))) => {
            share.ui.view.lock().unwrap().incoming_message = format!("Receive failed: {error}");
            share.ui.log(format!("Phone transfer failed: {error}"));
            failure(
                status,
                if status == StatusCode::INTERNAL_SERVER_ERROR {
                    "Could not save on the computer. Check its app and receive folder"
                } else {
                    &error
                },
            )
        }
        Err(_) => failure(
            StatusCode::REQUEST_TIMEOUT,
            "Transfer exceeded ten minutes. Please try again",
        ),
    }
}

type SaveError = (StatusCode, String);
async fn save(
    request: Request,
    folder: PathBuf,
    name: String,
    limit: usize,
    text: bool,
    active: Arc<std::sync::atomic::AtomicBool>,
) -> Result<(PathBuf, u64), SaveError> {
    let io_error = |e: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    tokio::fs::create_dir_all(&folder).await.map_err(io_error)?;
    let temporary = tempfile::Builder::new()
        .prefix(".snip2phone-incoming-")
        .suffix(".part")
        .tempfile_in(&folder)
        .map_err(io_error)?;
    let mut output = tokio::fs::File::from_std(temporary.reopen().map_err(io_error)?);
    let mut size = 0usize;
    if text {
        let bytes = axum::body::to_bytes(request.into_body(), limit)
            .await
            .map_err(|_| (StatusCode::PAYLOAD_TOO_LARGE, "Text limit is 1 MB".into()))?;
        std::str::from_utf8(&bytes)
            .map_err(|_| (StatusCode::BAD_REQUEST, "Text must be UTF-8".into()))?;
        output.write_all(&bytes).await.map_err(io_error)?;
        size = bytes.len();
    } else {
        let mut stream = request.into_body().into_data_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "File upload was interrupted".into(),
                )
            })?;
            size = size
                .checked_add(chunk.len())
                .filter(|n| *n <= limit)
                .ok_or((StatusCode::PAYLOAD_TOO_LARGE, "File limit is 512 MB".into()))?;
            output.write_all(&chunk).await.map_err(io_error)?;
        }
    }
    if size == 0 {
        return Err((StatusCode::BAD_REQUEST, "Nothing was received".into()));
    }
    output.flush().await.map_err(io_error)?;
    output.sync_all().await.map_err(io_error)?;
    drop(output);
    let mut random = [0u8; 6];
    getrandom::fill(&mut random).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let random: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let path = folder.join(format!("Phone-{seconds}-{random}-{name}"));
    if !active.load(std::sync::atomic::Ordering::Relaxed) {
        return Err((StatusCode::GONE, "Sharing stopped on the computer".into()));
    }
    temporary
        .persist_noclobber(&path)
        .map_err(|e| io_error(e.error))?;
    Ok((path, size as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, Bytes};
    use std::sync::atomic::{AtomicBool, Ordering};

    fn share(tool_mode: bool) -> (tempfile::TempDir, crate::Share) {
        let folder = tempfile::tempdir().unwrap();
        let ui = crate::ui::State::new();
        {
            let mut view = ui.view.lock().unwrap();
            view.cloud_settings.receive_snip_folder = Some(folder.path().join("downloads"));
            view.cloud_settings.receive_tool_folder = Some(folder.path().join("screenshots"));
        }
        (
            folder,
            crate::Share {
                bytes: Arc::new(Vec::new()),
                mime: "image/png",
                tool_mode,
                active: Arc::new(AtomicBool::new(true)),
                confirmation: "test-upload-token".into(),
                ui,
                network: crate::local_network::LocalNetwork {
                    address: "192.168.1.2".parse().unwrap(),
                    prefix: Some(24),
                    label: "Test".into(),
                },
            },
        )
    }
    fn request(body: impl Into<Body>) -> Request {
        Request::builder()
            .method("POST")
            .uri("/upload")
            .header("host", "127.0.0.1")
            .header("x-snip2phone-upload", "test-upload-token")
            .header("content-type", "image/png")
            .header("x-snip2phone-filename", "image.png")
            .body(body.into())
            .unwrap()
    }
    #[test]
    fn incoming_names_cannot_escape_or_keep_executable_extensions() {
        assert_eq!(
            safe_name("../../photo.png", "image/png", false).unwrap(),
            "photo.png"
        );
        assert_eq!(
            safe_name(r"C:\evil\photo.exe", "image/png", false).unwrap(),
            "photo.png"
        );
        assert!(safe_name("app.exe", "application/octet-stream", false).is_err());
        assert_eq!(
            safe_name("drawing.svg", "image/svg+xml", false).unwrap(),
            "drawing.svg"
        );
        assert_eq!(
            safe_name("anything.exe", "text/plain", true).unwrap(),
            "anything.txt"
        );
        assert!(
            safe_name("clip.MOV", "application/octet-stream", false)
                .unwrap()
                .ends_with(".mov")
        );
    }
    #[tokio::test]
    async fn interrupted_oversized_and_invalid_text_transfers_leave_no_saved_files() {
        let folder = tempfile::tempdir().unwrap();
        let active = Arc::new(AtomicBool::new(true));
        let chunks = futures_util::stream::iter([
            Ok::<_, std::io::Error>(Bytes::from_static(b"abc")),
            Ok(Bytes::from_static(b"def")),
        ]);
        let error = save(
            request(Body::from_stream(chunks)),
            folder.path().into(),
            "x.png".into(),
            4,
            false,
            active.clone(),
        )
        .await
        .unwrap_err();
        assert_eq!(error.0, StatusCode::PAYLOAD_TOO_LARGE);
        let chunks = futures_util::stream::iter([
            Ok(Bytes::from_static(b"abc")),
            Err(std::io::Error::other("connection lost")),
        ]);
        assert_eq!(
            save(
                request(Body::from_stream(chunks)),
                folder.path().into(),
                "x.png".into(),
                64,
                false,
                active.clone()
            )
            .await
            .unwrap_err()
            .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            save(
                request(vec![0xff]),
                folder.path().into(),
                "x.txt".into(),
                64,
                true,
                active.clone()
            )
            .await
            .unwrap_err()
            .0,
            StatusCode::BAD_REQUEST
        );
        active.store(false, Ordering::Relaxed);
        assert_eq!(
            save(
                request("abc"),
                folder.path().into(),
                "x.png".into(),
                64,
                false,
                active
            )
            .await
            .unwrap_err()
            .0,
            StatusCode::GONE
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
    #[tokio::test]
    async fn checks_current_token_origin_size_and_concurrency_before_writing() {
        let (folder, share) = share(false);
        let mut bad = request("test");
        bad.headers_mut().remove("x-snip2phone-upload");
        assert_eq!(
            upload(State(share.clone()), bad).await.status(),
            StatusCode::FORBIDDEN
        );
        let mut bad = request("test");
        bad.headers_mut()
            .insert("origin", "http://evil.invalid".parse().unwrap());
        assert_eq!(
            upload(State(share.clone()), bad).await.status(),
            StatusCode::FORBIDDEN
        );
        let mut bad = request("test");
        bad.headers_mut()
            .insert("host", "rebinding.invalid".parse().unwrap());
        bad.headers_mut()
            .insert("origin", "http://rebinding.invalid".parse().unwrap());
        assert_eq!(
            upload(State(share.clone()), bad).await.status(),
            StatusCode::FORBIDDEN
        );
        let mut bad = request("test");
        bad.headers_mut().insert(
            "content-length",
            (MAX_FILE + 1).to_string().parse().unwrap(),
        );
        assert_eq!(
            upload(State(share.clone()), bad).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
        let one = share
            .ui
            .incoming_uploads
            .clone()
            .try_acquire_owned()
            .unwrap();
        let two = share
            .ui
            .incoming_uploads
            .clone()
            .try_acquire_owned()
            .unwrap();
        assert_eq!(
            upload(State(share.clone()), request("test")).await.status(),
            StatusCode::TOO_MANY_REQUESTS
        );
        drop((one, two));
        share.active.store(false, Ordering::Relaxed);
        assert_eq!(
            upload(State(share.clone()), request("test")).await.status(),
            StatusCode::GONE
        );
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
    #[tokio::test]
    async fn stopping_sharing_cancels_an_incomplete_transfer() {
        let (folder, share) = share(false);
        let chunks = futures_util::stream::once(async {
            Ok::<_, std::io::Error>(Bytes::from_static(b"abc"))
        })
        .chain(futures_util::stream::pending());
        let upload_share = share.clone();
        let transfer = tokio::spawn(async move {
            upload(State(upload_share), request(Body::from_stream(chunks))).await
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        share.active.store(false, Ordering::Relaxed);
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(2), transfer)
                .await
                .unwrap()
                .unwrap()
                .status(),
            StatusCode::GONE
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(
            std::fs::read_dir(folder.path().join("downloads"))
                .unwrap()
                .count(),
            0
        );
    }
    #[cfg(windows)]
    #[tokio::test]
    async fn phone_page_receives_images_videos_and_unicode_text_in_each_mode() {
        for tool_mode in [false, true] {
            let (folder, share) = share(tool_mode);
            let ui = share.ui.clone();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let app = crate::share_router(share.clone());
            let server = tokio::spawn(async move {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
                )
                .await
                .unwrap();
            });
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();
            let page = client
                .get(format!("http://{address}/"))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap();
            assert!(
                page.contains("Send to this computer") && page.contains("id=\"outgoing\" hidden")
            );
            assert!(!page.contains("{{"));
            assert_eq!(
                client
                    .get(format!("http://{address}/image"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::NOT_FOUND
            );
            let target = folder.path().join(if tool_mode {
                "screenshots"
            } else {
                "downloads"
            });
            // Exercise a video larger than Axum's usual 2 MB extractor limit.
            let mut video = b"\0\0\0\x18ftypqt  phone-video".to_vec();
            video.resize(3 * 1024 * 1024, 0x42);
            let cases = [
                (
                    "/upload",
                    "..%2Fphoto.png",
                    "image/png",
                    b"\x89PNG\r\n\x1a\nphone-image".to_vec(),
                ),
                ("/upload", "clip.MOV", "video/quicktime", video),
                (
                    "/text",
                    "",
                    "text/plain;charset=utf-8",
                    "Hello from the phone 👋\n<script>not HTML</script>"
                        .as_bytes()
                        .to_vec(),
                ),
            ];
            let mut names = Vec::new();
            for (route, name, mime, bytes) in cases {
                let response = client
                    .post(format!("http://{address}{route}"))
                    .header("x-snip2phone-upload", "test-upload-token")
                    .header("x-snip2phone-filename", name)
                    .header("origin", format!("http://{address}"))
                    .header("content-type", mime)
                    .body(bytes.clone())
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::CREATED);
                let receipt: serde_json::Value = response.json().await.unwrap();
                let name = receipt["name"].as_str().unwrap();
                assert!(name.starts_with("Phone-"));
                assert_eq!(std::fs::read(target.join(name)).unwrap(), bytes);
                names.push(name.to_string());
            }
            assert_eq!(std::fs::read_dir(&target).unwrap().count(), 3);
            assert!(
                !folder
                    .path()
                    .join(if tool_mode {
                        "downloads"
                    } else {
                        "screenshots"
                    })
                    .exists()
            );
            assert!(ui.view.lock().unwrap().image_opened_at.is_none());
            assert!(ui.saved_copies.cleanup(true).is_empty());
            assert!(target.join(&names[0]).exists());
            assert!(
                ui.view
                    .lock()
                    .unwrap()
                    .last_received
                    .as_ref()
                    .unwrap()
                    .starts_with(&target)
            );
            server.abort();
        }
    }
}
