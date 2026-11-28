use std::{net::Ipv4Addr, os::windows::process::CommandExt, process::Command};

pub(super) struct FirewallRule {
    name: String,
    ui: std::sync::Arc<crate::ui::State>,
}

impl FirewallRule {
    pub(super) fn open(
        address: Ipv4Addr,
        ports: &str,
        multicast: bool,
        ui: std::sync::Arc<crate::ui::State>,
    ) -> Option<Self> {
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
            "Snip2Phone-{}-{ports}-{}",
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
                "remoteip=LocalSubnet",
                "profile=any",
            ])
            .arg(if multicast {
                "protocol=UDP"
            } else {
                "protocol=TCP"
            })
            .arg(format!("localport={ports}"))
            .arg(format!(
                "localip={}",
                if multicast {
                    format!("{address},224.0.0.251")
                } else {
                    address.to_string()
                }
            ))
            .arg(format!("program={}", executable.display()))
            .creation_flags(0x08000000)
            .output();
        match output {
            Ok(output) if output.status.success() => {
                ui.log(format!("Temporary inbound firewall rule enabled for this app, local address, and local subnet on port(s) {ports}."));
                Some(Self { name, ui })
            }
            _ => {
                ui.log("Could not add a temporary firewall rule. Administrator rights are required. If the phone cannot open the LAN page, restart Snip2Phone as administrator or allow this app through Windows Firewall.");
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
