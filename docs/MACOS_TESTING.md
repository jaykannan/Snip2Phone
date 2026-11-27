# macOS build and test notes

## Current status — read before testing

macOS is a **compile/test target only**, not a usable Wi-Fi sharing build yet. The app's macOS hotspot adapter is not implemented, so the share flow will stop when hotspot startup is attempted. Do not expect hotspot credentials/QR, an image web page, phone download, or automatic captive-portal behavior. The macOS hotkey and screen-capture dependencies have not been validated on a Mac. No macOS machine/device run has been verified by the maintainers.

These steps validate a native build, unit tests, CLI, and (optionally) the desktop capture/hotkey path. macOS privacy permissions can affect capture and global input monitoring. Testing those permissions does not test the missing hotspot functionality.

## Build on macOS (Apple Silicon or Intel)

1. Install Xcode Command Line Tools:

```sh
xcode-select --install
```

If already installed, confirm the active developer directory with `xcode-select -p`.

2. Install Rust stable using the official installer at <https://rustup.rs/>. Open a new Terminal window, then confirm:

```sh
rustup show
rustc --version
cargo --version
```

Rustup normally selects the native target automatically (`aarch64-apple-darwin` on Apple Silicon or `x86_64-apple-darwin` on Intel). Check with `rustc -vV`.

3. Build and test:

```sh
git clone https://github.com/JayKannan/Snip2Phone.git
cd Snip2Phone
cargo test
cargo fmt --check
cargo build --release
```

The executable should be `target/release/snip2phone`. Smoke-test argument parsing:

```sh
./target/release/snip2phone --help
```

Expected usage includes `snip2phone [--image path]`. Unit tests cover QR payload escaping and random-token generation; they do not require macOS privacy access, Wi-Fi, or a phone.

## Optional hotkey/capture probe

Use a normal interactive desktop session (not `sudo`) and a non-sensitive sample image. To test global hotkey and capture, run:

```sh
./target/release/snip2phone
```

Try `Ctrl+Shift+S` once. macOS may request Screen Recording and Accessibility/Input Monitoring permissions. Grant only the permissions macOS requests for this test, then quit and relaunch the app if necessary. If the hotkey/capture succeeds, the app is still expected to report that macOS hotspot creation is unsupported; that is the expected endpoint. Do not change network settings to work around it.

To exercise the image-input path without capturing the screen:

```sh
./target/release/snip2phone --image /path/to/a-test-image.png
```

This should also stop at the unsupported-hotspot message. Keep sample images non-sensitive. Do not disable Gatekeeper or install an unsigned app bundle; the current guide runs the locally built executable directly from Terminal.

## What to report

Please send:

- macOS version (`sw_vers`) and Mac chip/architecture (Intel or Apple Silicon).
- `rustc --version`, `cargo --version`, and the target shown by `rustc -vV`.
- Whether `cargo test`, `cargo fmt --check`, `cargo build --release`, and `--help` succeeded; include the first relevant error if a step fails.
- For the optional probe: whether macOS prompted for permissions, whether the hotkey registered/capture appeared to succeed, and the exact unsupported-hotspot message.

Do not send private screenshots, Wi-Fi passwords, or credentials.

## Not tested / not supported yet

- macOS hotspot creation/teardown and QR credentials.
- Phone connection, image HTTP page/download, and teardown after download on macOS.
- Captive-portal interception or automatic portal pop-up on any platform.
- Installer, signed app bundle, notarization, or distribution packaging.
- Universal binary creation; each native build targets the Mac's own architecture unless explicitly cross-compiled.
