# Platform support matrix

| Capability | Linux | Windows | macOS |
|---|---|---|---|
| Build target (dependency support permitting) | intended | intended | intended |
| Global hotkey / screen capture source | `rdev` / `xcap` (session permissions vary) | `rdev` / `xcap` (not validated) | `rdev` / `xcap` (screen recording/accessibility permissions required; not validated) |
| Hotspot create/stop | Implemented for NetworkManager (`nmcli`) only | Not implemented | Not implemented |
| Captive portal auto-detection interception | Not implemented | Not implemented | Not implemented |
| Native GUI QR | Not implemented (terminal QR only) | Not implemented | Not implemented |

The Rust code has platform branches, but that is not equivalent to a tested app on each OS. The immediate acceptance target should be Linux + NetworkManager on a Wi-Fi adapter capable of AP mode. Windows and macOS builds may additionally need platform-specific crate dependencies and signing/permission configuration.

## Linux prerequisites and caveats

- NetworkManager and `nmcli` must manage the Wi-Fi adapter.
- An AP-capable Wi-Fi adapter/driver is required; some adapters cannot be a hotspot while connected to Wi-Fi.
- NetworkManager commonly assigns `10.42.0.1` to its hotspot interface; this is assumed by the printed portal URL, not discovered dynamically yet.
- Stop targets only the unique SSID-named profile created for the current share and removes it; NetworkManager behavior still needs device testing.
- Screen capture and global input monitoring depend on the active desktop backend and permissions. X11 and Wayland behavior must be tested separately.

## Platform implementation checklist

1. Discover available Wi-Fi adapters and AP support without changing network state.
2. Request explicit user consent before creating a hotspot; preserve the prior connection state.
3. Implement create, address discovery, firewall/server binding, and teardown for each OS.
4. Test recovery after crash, unplugged adapter, denied permissions, and failed download.
5. Add GUI QR presentation and a reliable explicit Stop button.
6. Add OS-specific CI/build packaging and real-device test instructions/results.
