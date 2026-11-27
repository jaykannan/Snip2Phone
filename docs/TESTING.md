# Testing and device verification

## Automated checks

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```

`cargo test --no-default-features` is useful for checking the protocol/credential code where the native screen-capture system libraries are not installed, but does not validate capture integration. Default builds enable `native-capture` and may require platform libraries and desktop permissions.

## Linux manual smoke test

1. Confirm `nmcli device status` lists a Wi-Fi adapter; check that the driver supports AP mode.
2. Build and run in the logged-in desktop session: `cargo build --release && ./target/release/snip2phone`.
3. Press `Ctrl+Shift+S`. Confirm a new `Snip2Phone-*` SSID appears and the QR decodes as WPA.
4. Join from a test phone. If the OS does not show the landing page, manually open `http://10.42.0.1:8080/`.
5. Check that the screenshot preview is correct, download the PNG, and verify the hotspot profile disappears a few seconds after the request.
6. Check that no old Wi-Fi profiles were modified and no credentials or image files were left on disk.
7. Repeat tests for denied screen-capture permissions, adapter not supporting AP, port 8080 occupied, phone disconnected mid-download, and application termination.

Do not report manual tests as passed until each was actually run on the target OS/device. Automated unit tests do not emulate a phone, OS captive-network assistant, or Wi-Fi driver.

## Test matrix template

| Host OS/version | Desktop/session | Wi-Fi adapter/driver | Phone OS/version | Join | Landing page | Download | Teardown | Notes |
|---|---|---|---|---|---|---|---|---|
| Not yet tested | — | — | — | — | — | — | — | — |
