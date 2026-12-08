# Agent guidance

## Project context

Snip2Phone is a Rust screenshot/clipboard sharing app. Windows is the acceptance target: GPUI UI, native capture, tray integration, mDNS/Axum LAN sharing, Tool2Phone and phone-to-PC transfers. Linux/macOS feature parity is future work. Read [CONTRIBUTING.md](CONTRIBUTING.md), [architecture](docs/ARCHITECTURE.md), [security](docs/SECURITY.md) and the relevant testing guide before implementation changes.

Keep README.md concise and focused on installation and use. Detailed user instructions belong in [docs/USAGE.md](docs/USAGE.md); agent workflows belong here. Credit JayKannan as maintainer and Codex as an AI contributor; do not change Git identity to another configured account.

## Local and installed sessions

Debug sessions use the Snip2Phone Dev title, separate settings/tray identity/hostname, an OS-assigned LAN port and **Ctrl+Shift+Print Screen**. Installed release capture defaults to **Ctrl+Alt+Print Screen**. Debug builds must not make online update checks, apply staged updates or change installed startup preferences.

Installed settings remain under `%LOCALAPPDATA%\Snip2Phone`; local profiles live in its `Development` or `Portable` subdirectory and are scoped to the executable location. Preserve this isolation. Do not terminate, overwrite or reconfigure the installed release while testing a local copy. Use `--session-info` to inspect session ownership without opening the GUI.

Portable copies may defer global shortcuts to the installed app. `--enable-session-hotkey` explicitly enables that session's shortcut. Local/portable Tool2Phone testing requires `--show --enable-tool2phone` and selection of Tool2Phone mode. Only one copy per Windows login session can own the listener; report contention rather than taking it over.

Tool2Phone must passively observe Win+Shift+S, then require a new clipboard image within 30 seconds. Do not intercept/register that shortcut, change clipboard contents or watch/delete the user's Screenshots folder.

## Build and verification

Use Rust stable with MSVC C++ tools and the Windows SDK on Windows. A Developer PowerShell/command prompt supplies the native linker environment.

```sh
cargo fmt --check
cargo test --release --locked
cargo clippy --release --all-targets --locked -- -D warnings
cargo build --release --locked
python -m unittest discover -s scripts -p test_set_version.py
```

Use focused checks appropriate to the change. For documentation-only edits, verify links and the diff; rebuilding Rust is unnecessary. For capture changes, include a build with default features. Record actual manual verification and distinguish it from automated checks; notification history or COM activation does not prove a visible banner appeared. Do not claim phone scans, standby/resume or installer upgrades were exercised without evidence.

`--test-qr-notification` submits an eight-second sample QR using a separate sender identity, without capturing the screen or starting a LAN share. It checks native submission/activation and cleans up owned artifacts. Windows notification policy still applies.

## Behavioral requirements

- Cloud fallback is selected explicitly below the LAN QR; connection failure never uploads automatically.
- Native notification expiry and idle-sharing expiry are distinct from file deletion. Idle expiry returns to capture/listening in the selected mode and waits for active uploads.
- Deletion waits for image-open confirmation and only tracks app-created copies. Preserve original input files and received uploads.
- Tray recovery retries quietly; it must not foreground the window after a transient taskbar/Explorer failure.
- Preserve close-to-tray, opt-in startup, hidden activity logs by default, multi-monitor capture and per-mode receive folders.
- Keep logs free of screenshot contents, tokens and provider sharing links. Do not commit captured images or personal configuration.

## Git and releases

Use the repository-local JayKannan identity; GitHub attribution is `555988+jaykannan@users.noreply.github.com`. Keep existing release tags immutable. Do not rewrite history or change branch protection without an explicit request.

Create and push version tags only when the user explicitly asks. CI builds only on `v*` tag pushes; do not add ordinary branch/PR build triggers for convenience. Maintain reviewed full commit pins and version comments for workflow actions.

Before a requested release, write `release-notes/vVERSION.md` covering functional updates since the preceding release, stamp Cargo.toml/Cargo.lock with `python scripts/set_version.py --tag vVERSION`, and run appropriate checks. The tag, app version, EXE metadata and MSI version must agree. See [docs/RELEASING.md](docs/RELEASING.md) for packaging, publication and updater details. Never move a published tag to rerun a changed workflow.
