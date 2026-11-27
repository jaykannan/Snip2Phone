# Architecture

## Current flow

`rdev` observes global key events. On `Ctrl+Shift+S`, `xcap` captures the first monitor and encodes it as PNG in memory. `start_hotspot` selects a Wi-Fi interface from `nmcli device`, creates an AP profile whose unique ID is the random SSID, and returns the generated SSID/password. `stop_hotspot` removes only that temporary profile. `qrcode` renders a Wi-Fi-standard payload to terminal Unicode. Axum serves `/` (preview), `/image` (inline bytes), and `/download` (PNG attachment). A download schedules a stop signal; `serve` shuts down and asks NetworkManager to remove that profile.

## Components and boundaries

- `capture_primary`: capture backend; currently captures the entire primary display, not a selectable rectangle.
- `hotkey_loop`: global hotkey event listener. Desktop permissions/session type can affect availability.
- `start_hotspot` / `stop_hotspot`: OS-specific network lifecycle. Only Linux NetworkManager is implemented.
- `wifi_payload`: formats the standard `WIFI:T:WPA;S:...;P:...;;` QR payload.
- Axum routes: local image page and PNG delivery.

## Design direction

Separate platform adapters behind `CaptureBackend`, `HotkeyBackend`, `HotspotBackend`, and `PortalServer` traits before adding platform-specific implementations. A future native window should display the QR and local URL, expose an explicit Stop action, and report whether OS hotspot shutdown succeeded. Bind the HTTP service only to the hotspot interface, use an unpredictable per-session path/token, and shut down reliably on errors/signals.
