# Architecture

## Current flow

`rdev` observes global key events. On `Ctrl+Shift+S`, `xcap` captures the first monitor and encodes it as PNG in memory. `start_hotspot` selects a Wi-Fi interface from `nmcli device`, creates an AP profile whose unique ID is the random SSID, and returns the generated SSID/password. `stop_hotspot` removes only that temporary profile. `qrcode` renders a Wi-Fi-standard payload to terminal Unicode. Axum serves `/` (preview), `/image` (inline bytes), and `/download` (PNG attachment). A download schedules a stop signal; `serve` shuts down and asks NetworkManager to remove that profile.

## Components and boundaries

- `capture_primary`: capture backend; currently captures the entire primary display, not a selectable rectangle.
- `hotkey_loop`: global hotkey event listener. Desktop permissions/session type can affect availability.
- `start_hotspot` / `stop_hotspot`: OS-specific network lifecycle. Linux uses NetworkManager. Windows uses NetworkOperatorTetheringManager with existing Mobile Hotspot credentials and discovers the Wi-Fi Direct IPv4 address. Owned Windows sessions stop through RAII cleanup.
- `wifi_payload`: formats the standard `WIFI:T:WPA;S:...;P:...;;` QR payload.
- Axum routes: local image page and PNG delivery.

## Design direction

Separate platform adapters behind `CaptureBackend`, `HotkeyBackend`, `HotspotBackend`, and `PortalServer` traits before adding platform-specific implementations. The Windows window displays QR codes, the local URL, status, Stop, and activity logs. Follow-up work includes an unpredictable per-session image URL/token and reliable cleanup after forced termination.

Windows runs a compact GPUI window on its own message thread. Shared state conveys capture/startup/download progress, errors, and an in-memory QR. Capture sends through the existing hotkey channel. Stop and close cancel the share through the server loop so owned hotspot cleanup completes before the worker exits.

The Windows interface uses GPUI 0.2.2, the GPU-accelerated Rust framework from Zed. Its custom title bar, controls, QR canvas, and scrollable activity panel run on a dedicated UI thread. Shared state is refreshed on a 150 ms timer. Closing the window signals the existing sharing worker to cancel and release its hotspot and firewall resources.
