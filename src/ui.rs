use qrcode::QrCode;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::Sender,
};
use std::{collections::VecDeque, time::Instant};

pub(crate) struct View {
    pub status: String,
    pub network: String,
    pub url: String,
    pub qr: Option<QrCode>,
    pub page_qr: Option<QrCode>,
    pub page_mode: bool,
    pub logs: VecDeque<String>,
    pub log_revision: u64,
    pub busy: bool,
    pub finished: bool,
}

pub(crate) struct State {
    pub view: Mutex<View>,
    started: Instant,
    pub stop: AtomicBool,
    pub closed: AtomicBool,
}

impl State {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            started: Instant::now(),
            view: Mutex::new(View {
                status: "Ready. Press Ctrl+Shift+S or Capture.".into(),
                network: String::new(),
                url: String::new(),
                qr: None,
                page_qr: None,
                page_mode: false,
                logs: VecDeque::new(),
                log_revision: 0,
                busy: false,
                finished: false,
            }),
            stop: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        })
    }

    pub fn log(&self, message: impl AsRef<str>) {
        let elapsed = self.started.elapsed().as_secs();
        let line = format!(
            "{:02}:{:02}  {}",
            elapsed / 60,
            elapsed % 60,
            message.as_ref()
        );
        let mut view = self.view.lock().unwrap();
        if view.logs.len() == 200 {
            view.logs.pop_front();
        }
        view.logs.push_back(line);
        view.log_revision += 1;
    }
}

pub(crate) struct Ui {
    pub state: Arc<State>,
    #[cfg(windows)]
    window: Option<std::thread::JoinHandle<()>>,
}

impl Ui {
    pub fn new(capture: Sender<()>) -> Self {
        let state = State::new();
        #[cfg(windows)]
        let window = {
            let state = state.clone();
            Some(std::thread::spawn(move || {
                if let Err(error) = native::run(state.clone(), capture) {
                    eprintln!("Could not open Snip2Phone window: {error}");
                    state.closed.store(true, Ordering::Relaxed);
                }
            }))
        };
        #[cfg(not(windows))]
        let _ = capture;
        Self {
            state,
            #[cfg(windows)]
            window,
        }
    }

    pub fn status(&self, message: impl Into<String>, busy: bool) {
        let message = message.into();
        self.state.log(&message);
        let mut view = self.state.view.lock().unwrap();
        view.status = message;
        view.busy = busy;
        view.qr = None;
        view.page_qr = None;
        view.network.clear();
        view.url.clear();
    }

    pub fn ready(&self, ssid: &str, url: String, qr: QrCode) {
        let mut view = self.state.view.lock().unwrap();
        view.status = "Scan to join Wi-Fi, then open the address below.".into();
        view.network = ssid.into();
        view.page_qr = QrCode::new(url.as_bytes()).ok();
        view.page_mode = false;
        view.url = url;
        view.qr = Some(qr);
    }

    pub fn closed(&self) -> bool {
        self.state.closed.load(Ordering::Relaxed)
    }
    pub fn reset_stop(&self) {
        self.state.stop.store(false, Ordering::Relaxed);
    }
    pub async fn cancelled(&self) {
        loop {
            if self.closed() || self.state.stop.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
    pub fn wait(mut self) {
        self.state.view.lock().unwrap().finished = true;
        #[cfg(windows)]
        if let Some(window) = self.window.take() {
            let _ = window.join();
        }
        #[cfg(not(windows))]
        let _ = &mut self;
    }
}

#[cfg(windows)]
#[path = "ui/gpui_window.rs"]
mod native;
