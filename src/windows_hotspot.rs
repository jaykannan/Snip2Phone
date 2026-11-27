use super::Hotspot;
use std::{
    net::Ipv4Addr, os::windows::process::CommandExt, process::Command, thread, time::Duration,
};
use windows::Networking::{
    Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation},
    NetworkOperators::{
        NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus,
        TetheringOperationalState,
    },
};

pub(super) struct Session {
    manager: NetworkOperatorTetheringManager,
    started: bool,
    ui: std::sync::Arc<crate::ui::State>,
    profile: ConnectionProfile,
}

impl Session {
    pub(super) fn stop(&mut self) {
        if !self.started {
            return;
        }
        let result = (|| -> windows::core::Result<_> {
            self.manager.StopTetheringAsync()?.join()?.Status()
        })();
        match result {
            Ok(TetheringOperationStatus::Success) => {
                self.started = false;
                self.ui.log("Windows Mobile Hotspot stopped.");
            }
            Ok(status) => self.ui.log(format!(
                "Mobile Hotspot stop failed: {status:?}. Turn it off in Windows Settings."
            )),
            Err(error) => self.ui.log(format!(
                "Mobile Hotspot stop failed: {error}. Turn it off in Windows Settings."
            )),
        }
    }
}

impl Session {
    pub(super) async fn monitor(&self) {
        let mut previous = None;
        let mut connectivity = None;
        let started = std::time::Instant::now();
        let mut waiting_logged = false;
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        loop {
            interval.tick().await;
            let level = self.profile.GetNetworkConnectivityLevel().ok();
            if level != connectivity {
                self.ui.log(format!(
                    "Upstream connectivity reported by Windows: {level:?}"
                ));
                connectivity = level;
            }
            if !waiting_logged
                && previous == Some(0)
                && started.elapsed() >= Duration::from_secs(30)
            {
                self.ui.log("No device has joined yet. Confirm the Wi-Fi join on the phone; the page QR only works after joining this hotspot.");
                waiting_logged = true;
            }
            match self.manager.ClientCount() {
                Ok(count) if previous != Some(count) => {
                    self.ui.log(format!("Wi-Fi devices connected: {count}"));
                    if count > 0 {
                        let mut view = self.ui.view.lock().unwrap();
                        view.page_mode = true;
                        view.status = "Device joined. Scan the page QR to open your image.".into();
                    }
                    previous = Some(count);
                }
                Err(error) => {
                    self.ui
                        .log(format!("Could not read connected-device count: {error}"));
                    std::future::pending::<()>().await;
                }
                _ => {}
            }
        }
    }
}

fn internet_profile(ui: &crate::ui::Ui) -> Result<ConnectionProfile, String> {
    let current = NetworkInformation::GetInternetConnectionProfile().ok();
    let usable = |profile: &ConnectionProfile| {
        profile.GetNetworkConnectivityLevel().ok() == Some(NetworkConnectivityLevel::InternetAccess)
    };
    let physical = |profile: &ConnectionProfile| {
        profile
            .NetworkAdapter()
            .and_then(|adapter| adapter.IanaInterfaceType())
            .is_ok_and(|kind| kind == 6 || kind == 71)
    };
    let profile = current.as_ref().filter(|profile| usable(profile) && physical(profile)).cloned()
        .or_else(|| NetworkInformation::GetConnectionProfiles().ok()?.into_iter().find(|profile| usable(profile) && physical(profile)))
        .or_else(|| current.filter(usable))
        .ok_or("Windows reports no upstream internet connection. Connect the PC to Wi-Fi or Ethernet first.")?;
    let capability =
        NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&profile)
            .map_err(|error| format!("Could not check internet-sharing capability: {error}"))?;
    ui.state.log(format!(
        "Windows internet-sharing capability: {capability:?}"
    ));
    if capability != TetheringCapability::Enabled {
        return Err(format!(
            "Windows cannot share this connection: {capability:?}"
        ));
    }
    let name = profile.ProfileName().map_err(|error| error.to_string())?;
    let kind = profile
        .NetworkAdapter()
        .and_then(|adapter| adapter.IanaInterfaceType())
        .unwrap_or(0);
    ui.state.log(format!(
        "Sharing internet from {name} (interface type {kind})."
    ));
    Ok(profile)
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

fn address() -> Result<Ipv4Addr, String> {
    // ICS assigns the local address to a Wi-Fi Direct virtual adapter.
    // Query the assigned address instead of assuming the default ICS subnet.
    let script = "$ErrorActionPreference='Stop'; Get-NetAdapter -IncludeHidden | Where-Object { $_.InterfaceDescription -like '*Wi-Fi Direct*' -and $_.Status -eq 'Up' } | ForEach-Object { Get-NetIPAddress -InterfaceIndex $_.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue } | Where-Object { $_.IPAddress -notlike '169.254.*' -and $_.AddressState -eq 'Preferred' } | Select-Object -ExpandProperty IPAddress";
    for _ in 0..10 {
        let output = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(0x08000000)
            .output()
            .map_err(|error| format!("Could not query Mobile Hotspot address: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "Could not query Mobile Hotspot address: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        let addresses: Vec<Ipv4Addr> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect();
        if addresses.len() == 1 && std::net::TcpListener::bind((addresses[0], 0)).is_ok() {
            return Ok(addresses[0]);
        }
        thread::sleep(Duration::from_millis(500));
    }
    Err("Could not identify a unique Mobile Hotspot IPv4 address".into())
}

pub(super) fn start(ui: &crate::ui::Ui) -> Result<Hotspot, String> {
    let profile = internet_profile(ui)?;
    let create = || -> windows::core::Result<_> {
        let manager = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile)?;
        let config = manager.GetCurrentAccessPointConfiguration()?;
        let ssid = config.Ssid()?.to_string();
        let password = config.Passphrase()?.to_string();
        let state = manager.TetheringOperationalState()?;
        Ok((manager, ssid, password, state))
    };
    let (manager, ssid, password, state) = create().map_err(|error| format!("Windows Mobile Hotspot is unavailable: {error}. Check Settings > Network & internet > Mobile hotspot and the internet connection."))?;
    if state != TetheringOperationalState::On && state != TetheringOperationalState::Off {
        return Err("Windows Mobile Hotspot is changing state. Try again shortly.".into());
    }
    let mut session = Session {
        manager,
        started: false,
        ui: ui.state.clone(),
        profile,
    };
    if state == TetheringOperationalState::Off {
        ui.state
            .log("Enabling Mobile Hotspot and Windows Internet Connection Sharing…");
        let status = (|| -> windows::core::Result<_> {
            session.manager.StartTetheringAsync()?.join()?.Status()
        })()
        .map_err(|error| format!("Could not enable Windows Mobile Hotspot: {error}"))?;
        if status != TetheringOperationStatus::Success {
            return Err(format!(
                "Could not enable Windows Mobile Hotspot: {status:?}"
            ));
        }
        session.started = true;
    } else {
        ui.state.log("Reusing an active hotspot. Its upstream is controlled by Windows Settings; it will stay on after sharing.");
    }
    ui.state
        .log("Waiting for the hotspot DHCP interface to become ready…");
    let address = address()?;
    ui.state.log(format!(
        "Hotspot ready at {address}. Waiting for a phone to join."
    ));
    Ok(Hotspot {
        ssid,
        password,
        address,
        session,
    })
}

pub(super) struct FirewallRule {
    name: String,
    ui: std::sync::Arc<crate::ui::State>,
}

impl FirewallRule {
    pub(super) fn open(address: Ipv4Addr, ui: std::sync::Arc<crate::ui::State>) -> Option<Self> {
        let executable = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                ui.log(format!(
                    "Could not locate executable for firewall rule: {error}"
                ));
                return None;
            }
        };
        let name = format!(
            "Snip2Phone-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        );
        let output = Command::new("netsh.exe")
            .args(["advfirewall", "firewall", "add", "rule"])
            .arg(format!("name={name}"))
            .args([
                "dir=in",
                "action=allow",
                "protocol=TCP",
                "localport=80,8080",
                "remoteip=LocalSubnet",
                "profile=any",
            ])
            .arg(format!("localip={address}"))
            .arg(format!("program={}", executable.display()))
            .creation_flags(0x08000000)
            .output();
        match output {
            Ok(output) if output.status.success() => {
                ui.log("Temporary inbound firewall rule enabled for this app, hotspot address, and local subnet on ports 80/8080.");
                Some(Self { name, ui })
            }
            _ => {
                ui.log("Could not add a temporary firewall rule. Administrator rights are required. If Wi-Fi joins but the page fails, restart Snip2Phone as administrator or allow this app through Windows Firewall.");
                None
            }
        }
    }
}

impl Drop for FirewallRule {
    fn drop(&mut self) {
        let output = Command::new("netsh.exe")
            .args(["advfirewall", "firewall", "delete", "rule"])
            .arg(format!("name={}", self.name))
            .creation_flags(0x08000000)
            .output();
        match output {
            Ok(output) if output.status.success() => {
                self.ui.log("Temporary inbound firewall rule removed.")
            }
            _ => self.ui.log(format!(
                "Could not remove temporary firewall rule {}. Remove it in Windows Firewall.",
                self.name
            )),
        }
    }
}
