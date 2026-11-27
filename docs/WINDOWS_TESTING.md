# Windows x64 build and test notes

## Current status — read before testing

Windows x64 is a **compile/test target only**, not a usable Wi-Fi sharing build yet. The app's Windows hotspot adapter intentionally returns “unsupported”; after a screenshot or `--image` input, the sharing flow stops at hotspot startup. Do not expect a hotspot, QR credentials, image page, phone download, or automatic captive-portal behavior on Windows. No Windows machine/device run has been verified by the maintainers.

The purpose of the Windows steps below is to confirm that Rust dependencies, Windows screen capture/hotkey integration, and the command-line interface compile and run. Please send back the command output and Windows version. This feedback helps validate the Windows baseline; it does not test the missing hotspot feature.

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

Expected usage includes `snip2phone [--image path]`. `cargo test` currently exercises QR payload escaping and random-token generation; it does not require a Wi-Fi adapter or launch a desktop capture.

## Optional hotkey/capture probe

From a normal interactive desktop session (not an elevated shell), run:

```powershell
.\target\release\snip2phone.exe
```

If Windows prompts for firewall access, deny public-network access; do not expose this prototype to public networks. Try `Ctrl+Shift+S` once. The Windows hotkey/capture integration has not been validated, and the current implementation will then report that Windows hotspot creation is unsupported. That expected limitation ends the sharing flow. You may report whether the hotkey registered and whether screenshot capture appeared to succeed before the error, but do not troubleshoot or change Windows hotspot settings for this build.

For a minimal invocation that skips taking a screenshot, supply a local image:

```powershell
.\target\release\snip2phone.exe --image C:\path\to\a-test-image.png
```

This is also expected to stop at the unsupported-hotspot message. Use a non-sensitive sample image; image bytes are private data even though this build should not start its web server.

## What to report

Please send:

- Windows edition/version and whether it is x64.
- `rustc --version` and `cargo --version`.
- Whether `cargo test`, `cargo fmt --check`, and `cargo build --release` succeeded; include the first relevant error if any failed.
- Whether `--help` ran.
- For the optional probe: whether the hotkey registered, any capture result/error, and the exact unsupported-hotspot message. Do **not** send screenshots containing private content or any Wi-Fi credentials.

## Not tested / not supported yet

- Windows hotspot creation/teardown and associated QR credentials.
- Phone connection, image HTTP page/download, and teardown after download on Windows.
- Captive-portal interception or automatic portal pop-up on any platform.
- Installer/signing/distribution packaging. Run the executable from the repository build directory only.
