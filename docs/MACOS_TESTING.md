<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# macOS build notes

macOS is an unverified build target with capture/hotkey and LAN code. It currently has no GUI or QR/fallback controls, so it does not provide the Windows interactive experience.

Install Xcode Command Line Tools and Rust stable, then run `cargo test`, `cargo fmt --check` and `cargo build --release`. Use `target/release/snip2phone --image /path/to/sample.png` with a non-sensitive image to exercise LAN startup and inspect the printed URL. Desktop capture requires Screen Recording access; global input may require Accessibility/Input Monitoring. The fixed Print Screen shortcut may be impractical on Mac keyboards.

No Mac device run, phone delivery, packaging, signing or notarization is verified. Do not change network settings to test this application. See [Testing](TESTING.md) for checks to run once interactive platform support exists.
