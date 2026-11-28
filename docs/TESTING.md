<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Testing

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Tests cover HTTP image delivery, peer/subnet reporting, hotkey registration and persistence, monitor geometry/composition, and owned-file cleanup/link validation. `cargo test --no-default-features` skips native capture integration. It still needs the platform's other native dependencies.

Use generated non-sensitive images and an isolated sync-test folder. Verify:

1. Capture modes, minimization, cancellation, restore and monitor selection.
2. LAN hostname QR and IP QR both serve the same image. A host check does not report a connected phone.
3. A configured sync folder remains empty while waiting for LAN access, even after the 30-second suggestion.
4. Only selecting the below-QR fallback writes a PNG. Cancelling the folder picker keeps LAN sharing active.
5. The cloud QR appears only with an actual supplied HTTPS provider link. Folder links open folders; image links open images.
6. Close cleanup unchecked preserves copies; checked deletes only app-created files. Original input and unrelated folder files survive.
7. Unopened copies survive both expired timers and Quit. Remote image-load confirmation starts the timeout; a local callback, GET request or download request alone must not do so. Repeated confirmations must not extend it. Cloud cleanup needs manual confirmation. Timeout cleanup deletes opened copies while open and stops LAN sharing. Disabling timeout preserves copies; policy changes affect existing current-session copies.
8. Missing folders, read-only directories, invalid links, occupied ports and firewall errors remain visible and recoverable.

Phone, cloud provider and physical monitor checks require real devices/accounts. Do not report them as passed based on unit tests or host-local requests.

Verify the new icon in Explorer and the taskbar, the README banner/doc badges, default checked cleanup options, collapsed Activity, and the branded phone page with dimensions, size and long-press/download guidance.

Windows background checks: a normal launch starts with a tray icon and hidden window; clicking the icon opens it. Close, minimize and Alt+F4 keep the process, hotkey and active LAN share running. Capture in the tray or by hotkey reveals the QR afterward. Tray/app Quit exits and applies cleanup only to opened owned copies. Test Explorer restart and tray-unavailable fallback. Verify Start with Windows initially reads off, registering the quoted EXE path only after opt-in, and removing only Snip2Phone's entry when disabled. Use a disposable Windows profile for sign-in testing; unit tests do not change real startup registration.
