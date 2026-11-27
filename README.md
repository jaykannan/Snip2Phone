# Snip2Phone

A Rust prototype for capturing the primary display with `Ctrl+Shift+S`, creating a short-lived Wi-Fi share, and letting a phone download the captured image from a local web page.

> **Status: early MVP, Linux-first.** The repository builds against a portable capture and hotkey layer, but hotspot creation is implemented for Linux + NetworkManager and Windows Mobile Hotspot. macOS hotspot control, automatic captive-portal interception, region selection, packaging, and end-to-end phone testing are not implemented. The [Windows x64](docs/WINDOWS_TESTING.md) guide covers Mobile Hotspot sharing. The [macOS](docs/MACOS_TESTING.md) build still stops at hotspot startup. Windows phone sharing is unresolved following a failed user trial. See [the handoff and next steps](docs/ROADMAP.md). Do not treat this as a finished cross-platform app yet.

## What works in this prototype

- GPU-rendered Windows interface built with GPUI shows progress/errors, Wi-Fi QR, network name, and sharing address, with Capture and Stop sharing controls. Closing it cancels sharing and cleans up an app-started hotspot.
- Rust desktop process; `Ctrl+Shift+S` asks the OS to capture the primary monitor.
- Windows Mobile Hotspot uses the existing Windows Settings SSID/password, starts automatically, and stops after sharing when started by this app. An already active hotspot stays on. The portal binds to the discovered hotspot IPv4 address.
- Linux hotspot via `nmcli`, with a fresh SSID and random WPA passphrase per capture.
- Wi-Fi and image-page QRs displayed in the Windows window. QR payloads and Wi-Fi passwords stay out of activity logs.
- Local Axum page shows the image and provides a PNG download. Windows has an in-memory activity log and Android/Apple HTTP probe handlers. Automatic captive-portal discovery remains pending.
- A download request schedules shutdown after three seconds. Linux removes the unique session profile. Windows stops a hotspot started by the app.
- `--image PATH` lets you try the sharing path with an existing image without taking a screenshot.

## Build / run (Linux prototype)

Prerequisites: Rust stable, a logged-in graphical session, NetworkManager (`nmcli`), a Wi-Fi adapter that supports AP mode, and permissions required by your desktop/session for screenshot and global hotkey access. On Ubuntu/Debian, install native build dependencies with `sudo apt-get install build-essential pkg-config libpipewire-0.3-dev libxkbcommon-dev libwayland-dev libgbm-dev libegl1-mesa-dev libxtst-dev`.

```sh
cargo build --release
./target/release/snip2phone
```

Press `Ctrl+Shift+S`. Scan the terminal's Wi-Fi QR with your phone. If the phone does not open the page automatically, visit `http://10.42.0.1:8080/` manually. Select **Download image**; the program waits three seconds, then attempts to stop the hotspot.

Test with an existing image:

```sh
./target/release/snip2phone --image ./sample.png
```

`Ctrl+C` exits the process; during an active share, the hotspot cleanup is best-effort. Only use a trusted private network while testing. Port 8080 is bound to the hotspot IPv4 address while sharing is active.

## Important captive portal limitation

This prototype does **not** configure DNS hijacking, HTTP redirection, or the special Apple/Android captive-network detection endpoints. Those systems often use HTTPS and platform-specific probes; a Wi-Fi QR code cannot by itself force them to show this page. Open the printed local URL manually if the phone does not present it. A robust captive portal needs platform-specific network configuration and careful security review; it is not safe to claim full captive portal behavior here.

## Safety and privacy

- Captured image bytes are held in process memory and served locally; there is no cloud upload or persistent image storage.
- The generated Wi-Fi password is random and only supplied to NetworkManager and embedded in the QR payload. Avoid screenshots/photos of the QR after sharing.
- The image server listens on the hotspot IPv4 address on port 8080. Anyone able to reach that address during the session may fetch the image.
- A download request triggers hotspot shutdown after a short delay; there is no acknowledgement that the phone completed saving the file.

## Development

```sh
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

See [architecture](docs/ARCHITECTURE.md), [platform support](docs/PLATFORM_SUPPORT.md), [security notes](docs/SECURITY.md), [test instructions](docs/TESTING.md), [Windows x64 test guide](docs/WINDOWS_TESTING.md), [macOS test guide](docs/MACOS_TESTING.md), [roadmap](docs/ROADMAP.md), and [contributing](CONTRIBUTING.md).

## License

MIT; see [LICENSE](LICENSE).
