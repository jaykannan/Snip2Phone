use mdns_sd::{DaemonEvent, IfKind, ServiceDaemon, ServiceInfo};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Duration,
};

pub(crate) struct Announcement {
    daemon: ServiceDaemon,
    events: mdns_sd::Receiver<DaemonEvent>,
    pub hostname: String,
    original_hostname: String,
}

impl Announcement {
    pub async fn start(address: Ipv4Addr, port: u16) -> Result<Self, String> {
        let daemon = ServiceDaemon::new().map_err(|error| error.to_string())?;
        let events = daemon.monitor().map_err(|error| error.to_string())?;
        #[cfg(windows)]
        let hostname = crate::session::current().hostname.clone();
        #[cfg(not(windows))]
        let hostname = "snip2phone.local.".to_string();
        let mut announcement = Self {
            daemon,
            events,
            original_hostname: hostname.clone(),
            hostname,
        };
        announcement
            .daemon
            .disable_interface(IfKind::All)
            .map_err(|error| error.to_string())?;
        announcement
            .daemon
            .enable_interface(IfKind::Addr(IpAddr::V4(address)))
            .map_err(|error| error.to_string())?;
        announcement
            .daemon
            .disable_interface(IfKind::IPv6)
            .map_err(|error| error.to_string())?;
        let mut info = ServiceInfo::new(
            "_http._tcp.local.",
            announcement.hostname.trim_end_matches(".local."),
            &announcement.hostname,
            IpAddr::V4(address),
            port,
            &[("path", "/")][..],
        )
        .map_err(|error| error.to_string())?;
        info.set_requires_probe(true);
        announcement
            .daemon
            .register(info)
            .map_err(|error| error.to_string())?;
        let ready = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match announcement
                    .events
                    .recv_async()
                    .await
                    .map_err(|error| error.to_string())?
                {
                    DaemonEvent::Announce(_, _) => {
                        return Ok::<(), String>(());
                    }
                    DaemonEvent::NameChange(change)
                        if change.original == announcement.original_hostname =>
                    {
                        announcement.hostname = change.new_name
                    }
                    DaemonEvent::Error(error) => return Err(error.to_string()),
                    _ => {}
                }
            }
        })
        .await
        .map_err(|_| "Hostname discovery is unavailable on this interface".to_string())?;
        ready?;
        Ok(announcement)
    }

    pub fn url(&self, port: u16) -> String {
        format!("http://{}:{port}/", self.hostname.trim_end_matches('.'))
    }

    pub async fn monitor(&self, state: Arc<crate::ui::State>, port: u16) {
        while let Ok(event) = self.events.recv_async().await {
            match event {
                DaemonEvent::NameChange(change) if change.original == self.original_hostname => {
                    let url = format!("http://{}:{port}/", change.new_name.trim_end_matches('.'));
                    let mut view = state.view.lock().unwrap();
                    if !view.cloud_active {
                        view.qr = qrcode::QrCode::new(url.as_bytes()).ok();
                        view.url = url;
                    }
                    drop(view);
                    state.log("Friendly hostname was updated after a network name conflict.");
                }
                DaemonEvent::Error(_) => {
                    state.view.lock().unwrap().use_ip_address = true;
                    state.log("Friendly hostname discovery failed. Switched the QR to the LAN IP address.");
                }
                _ => {}
            }
        }
        std::future::pending::<()>().await;
    }
}
impl Drop for Announcement {
    fn drop(&mut self) {
        let _ = self.daemon.shutdown();
    }
}
