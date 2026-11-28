use std::net::{IpAddr, Ipv4Addr};

#[derive(Clone)]
pub(crate) struct LocalNetwork {
    pub address: Ipv4Addr,
    pub prefix: Option<u8>,
    pub label: String,
}

impl LocalNetwork {
    pub fn contains(&self, peer: IpAddr) -> Option<bool> {
        let IpAddr::V4(peer) = peer.to_canonical() else {
            return None;
        };
        let prefix = self.prefix.filter(|prefix| *prefix <= 32)?;
        let mask = u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0);
        Some(u32::from(self.address) & mask == u32::from(peer) & mask)
    }
}

fn usable(address: Ipv4Addr) -> bool {
    !address.is_loopback()
        && !address.is_unspecified()
        && !address.is_link_local()
        && !address.is_multicast()
        && !address.is_broadcast()
}

#[cfg(windows)]
pub(crate) fn discover() -> Result<LocalNetwork, String> {
    use windows::Networking::{
        Connectivity::{NetworkConnectivityLevel, NetworkInformation},
        HostNameType,
    };

    let mut profiles = Vec::new();
    if let Ok(current) = NetworkInformation::GetInternetConnectionProfile() {
        profiles.push(current);
    }
    let available =
        NetworkInformation::GetConnectionProfiles().map_err(|error| error.to_string())?;
    profiles.extend(available);
    let hosts = NetworkInformation::GetHostNames().map_err(|error| error.to_string())?;
    for profile in profiles {
        if profile.GetNetworkConnectivityLevel().ok() == Some(NetworkConnectivityLevel::None) {
            continue;
        }
        let Ok(adapter) = profile.NetworkAdapter() else {
            continue;
        };
        // Prefer Ethernet and Wi-Fi over VPN/tunnel interfaces. Internet access
        // is optional, so an offline router can still carry the image share.
        if !adapter
            .IanaInterfaceType()
            .is_ok_and(|kind| kind == 6 || kind == 71)
        {
            continue;
        }
        let Ok(adapter_id) = adapter.NetworkAdapterId() else {
            continue;
        };
        for host in &hosts {
            if host.Type().ok() != Some(HostNameType::Ipv4) {
                continue;
            }
            let Ok(info) = host.IPInformation() else {
                continue;
            };
            if info
                .NetworkAdapter()
                .and_then(|adapter| adapter.NetworkAdapterId())
                .ok()
                != Some(adapter_id)
            {
                continue;
            }
            let Some(address) = host
                .CanonicalName()
                .ok()
                .and_then(|name| name.to_string().parse().ok())
            else {
                continue;
            };
            if usable(address) {
                return Ok(LocalNetwork {
                    address,
                    prefix: info.PrefixLength().and_then(|prefix| prefix.Value()).ok(),
                    label: profile
                        .ProfileName()
                        .map(|name| name.to_string())
                        .unwrap_or_else(|_| "Local network".into()),
                });
            }
        }
    }
    Err("No usable local IPv4 address was found. Connect the PC to Wi-Fi or Ethernet, or choose the cloud-folder option.".into())
}

#[cfg(not(windows))]
pub(crate) fn discover() -> Result<LocalNetwork, String> {
    // UDP connect consults the routing table without sending any packets.
    let socket =
        std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|error| error.to_string())?;
    socket
        .connect((Ipv4Addr::new(192, 0, 2, 1), 9))
        .map_err(|error| format!("Could not select a local network interface: {error}"))?;
    let IpAddr::V4(address) = socket.local_addr().map_err(|error| error.to_string())?.ip() else {
        return Err("No local IPv4 address is available".into());
    };
    if !usable(address) {
        return Err("Connect to Wi-Fi or Ethernet, or choose the cloud-folder option".into());
    }
    Ok(LocalNetwork {
        address,
        prefix: None,
        label: "Local network".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_the_actual_prefix_instead_of_assuming_a_slash_24() {
        let mut network = LocalNetwork {
            address: Ipv4Addr::new(192, 168, 4, 20),
            prefix: Some(23),
            label: String::new(),
        };
        assert_eq!(
            network.contains("192.168.5.42".parse().unwrap()),
            Some(true)
        );
        assert_eq!(
            network.contains("192.168.6.42".parse().unwrap()),
            Some(false)
        );
        assert_eq!(
            network.contains("::ffff:192.168.5.42".parse().unwrap()),
            Some(true)
        );
        network.prefix = Some(32);
        assert_eq!(network.contains(IpAddr::V4(network.address)), Some(true));
        assert_eq!(
            network.contains("192.168.4.21".parse().unwrap()),
            Some(false)
        );
        network.prefix = Some(0);
        assert_eq!(network.contains("10.0.0.1".parse().unwrap()), Some(true));
        network.prefix = None;
        assert_eq!(network.contains("192.168.4.21".parse().unwrap()), None);
        network.prefix = Some(33);
        assert_eq!(network.contains("192.168.4.21".parse().unwrap()), None);
    }
}
