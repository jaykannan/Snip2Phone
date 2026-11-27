# Windows x64 build and test notes

## Current status

Windows uses the built-in Mobile Hotspot through the Windows tethering API. Configure the network name/password under Windows Settings > Network & internet > Mobile hotspot and keep an upstream internet connection available. The user reported a failed phone-sharing attempt. The failure stage remains unidentified. See the investigation checklist in [ROADMAP.md](ROADMAP.md).

## Build on Windows 10/11 x64 (recommended: MSVC)

1. Install **Rust stable for x86_64-pc-windows-msvc** from <https://rustup.rs/>.
2. Install Microsoft **Visual Studio Build Tools 2022**, selecting **Desktop development with C++** (MSVC toolset and Windows 10/11 SDK). Restart the terminal after installation.
3. Open PowerShell and run:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup show
cargo --version
```

4. Clone the repository and build/test it:

```powershell
git clone https://github.com/JayKannan/Snip2Phone.git
Set-Location Snip2Phone
cargo test
cargo fmt --check
cargo build --release
```

The executable should be `target\release\snip2phone.exe`. To smoke-test argument parsing:

```powershell
.\target\release\snip2phone.exe --help
```

Expected usage includes `snip2phone [--image path]`. `cargo test` exercises QR payload escaping, random-token generation, and HTTP probe redirects; it does not require a Wi-Fi adapter or launch a desktop capture.

## Sharing smoke test

Run `target\release\snip2phone.exe --image C:\path\to\sample.png` with a non-sensitive image, or launch without arguments and press Ctrl+Shift+S. Confirm the GPUI window shows capture/startup progress, then join from a phone using its Wi-Fi QR and open the printed portal URL, then download the PNG. Allow local network access if Windows Firewall prompts.

Sharing ends three seconds after the download request. A hotspot started by the app should turn off. An already active hotspot should stay on. Also verify Ctrl+C during sharing and an occupied server port. Force termination may leave the hotspot enabled.

Report Windows version, Wi-Fi adapter/driver, phone OS, QR join, page load, PNG download, and teardown. Keep credentials, QR codes, and private screenshots out of reports.

Verify Stop sharing and closing the window both end sharing and stop an app-started hotspot. Startup and image errors should remain visible until the window is closed.

Captive portal interception and installer/signing remain pending.

## Local Windows verification

On 2026-11-27, the Windows x64 release passed four unit tests, formatting, and Clippy with warnings denied. A live test on the RZ616 Wi-Fi 6E adapter enabled Mobile Hotspot, discovered `192.168.137.1`, fetched the page and a generated sample PNG from the host, and confirmed automatic hotspot shutdown after download. This tests host-local HTTP delivery and hotspot lifecycle. Phone connection, firewall access from a phone, and physical hotkey capture remain unverified.

The previous Win32 window was checked with sample Wi-Fi credentials and its Stop/close controls were exercised. After the GPUI migration, only the new idle layout has been visually checked. New QR rendering, tab switching, Stop/close behavior, and phone delivery remain to be validated. The release uses the Windows GUI subsystem and attaches to an existing parent console for command-line output.

The later activity-log build passed five tests and host-local Android/Apple HTTP redirect and sample PNG checks. Its firewall-rule setup failed without administrator rights. These checks do not demonstrate phone-side internet forwarding or automatic captive-portal pop-up discovery.
