# Snip2Phone

A Rust prototype for capturing the primary display with `Ctrl+Shift+S`, creating a short-lived Wi-Fi share, and letting a phone download the captured image from a local web page.

> **Status: early MVP, Linux-first.** The repository builds against a portable capture and hotkey layer, but hotspot creation is currently implemented only for Linux + NetworkManager. Windows/macOS hotspot control, native QR presentation, automatic captive-portal interception, region selection, packaging, and end-to-end phone testing are not implemented. The [Windows x64](docs/WINDOWS_TESTING.md) and [macOS](docs/MACOS_TESTING.md) guides validate compilation and limited desktop behavior only; sharing stops because hotspot creation is unsupported. Do not treat this as a finished cross-platform app yet.

## What works in this prototype

- Rust desktop process; `Ctrl+Shift+S` asks the OS to capture the primary monitor.
- Linux hotspot via `nmcli`, with a fresh SSID and random WPA passphrase per capture.
- Wi-Fi QR rendered in the terminal; secrets are not written to disk or printed (the QR itself necessarily encodes the password).
- Local Axum page shows the image and provides a PNG download.
- After a successful download request, the local server stops and the NetworkManager hotspot profile named `Hotspot` is brought down.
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

`Ctrl+C` exits the process; during an active share, the hotspot cleanup is best-effort. Only use a trusted private network while testing. Port 8080 is bound on all host interfaces while sharing is active.

## Important captive portal limitation

This prototype does **not** configure DNS hijacking, HTTP redirection, or the special Apple/Android captive-network detection endpoints. Those systems often use HTTPS and platform-specific probes; a Wi-Fi QR code cannot by itself force them to show this page. Open the printed local URL manually if the phone does not present it. A robust captive portal needs platform-specific network configuration and careful security review; it is not safe to claim full captive portal behavior here.

## Safety and privacy

- Captured image bytes are held in process memory and served locally; there is no cloud upload or persistent image storage.
- The generated Wi-Fi password is random and only supplied to NetworkManager and embedded in the QR payload. Avoid screenshots/photos of the QR after sharing.
- The image server currently listens on `0.0.0.0:8080`; anyone able to reach the host on that port during the session may fetch the image. Use a firewall/trusted environment; a future version should bind only to the hotspot interface.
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
