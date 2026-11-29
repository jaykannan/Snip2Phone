<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Architecture

The Windows GPUI window runs on its own thread and refreshes shared state every 150 ms. Capture buttons and the native global hotkey feed the same capture channel. The cursor position is frozen before minimization. `screen_capture` composes physical monitor coordinates; `capture_selection` supplies rectangle and window overlays. Capture returns PNG bytes held in memory.

`local_network` selects an existing IPv4 interface. Axum binds that address on TCP 8080 with `/`, `/image`, `/download` and POST `/opened` routes. Responses use `Cache-Control: no-store`. Connection metadata records actual remote requests and compares the peer against the Windows subnet prefix. No request means the phone's reachability is unknown. A host-local request does not count as a connected phone.

`discovery` registers `_http._tcp.local.` through mdns-sd on the selected IPv4 interface. Probing resolves name conflicts before presenting the friendly hostname. A monitor updates changed names and switches to the IP QR on discovery errors. The IP QR remains manually selectable. `firewall` attempts scoped, app-specific rules, releasing its exact temporary rule names on teardown.

After 30 seconds without a remote request the app suggests troubleshooting. It never selects cloud sharing automatically. Only the below-QR fallback button signals `cloud_requested`; a missing folder opens the folder picker first. The LAN server and discovery stop before the cloud copy is created.

`cloud::Settings` persists the folder, optional provider folder link and cleanup options atomically. `SavedCopies` records exact uniquely generated file paths owned by this process. It saves PNG bytes in the selected folder and lets the external sync client handle uploading. No provider authentication or upload-completion claim is made. An HTTPS link supplied by the user becomes the cloud QR, with a folder link clearly identified as opening a folder.

The image page confirms image load only in a visible tab through POST `/opened` with a per-session confirmation value. Remote confirmation sets a separate opened status; host-local callbacks are ignored. It confirms browser delivery rather than a successful save. Cloud providers cannot report back, so their copies require an explicit user confirmation in the app.

Both cleanup options default on. A cleanup worker checks deadlines every second while open. Unopened copies are excluded even during close cleanup, and deadlines start at first confirmed opening. Repeated callbacks do not extend the deadline. Current-session copies are removed only when a selected policy requires it. Policy changes apply to tracked copies. Deletion failure is logged and retried. Explicit Quit waits for the sharing worker then runs exit cleanup. Closing the window only hides it and keeps the worker running. Force termination and copies from previous app launches are outside this registry. Original input files are never registered for deletion.

A selected timeout also stops LAN sharing and releases its image. Download requests keep sharing available, allowing browser save/share actions until the selected timeout, Stop or Quit. All network services stop on Stop or Quit. No Wi-Fi configuration, tethering or captive-network interception remains.

## Windows background lifecycle

`tray` creates a native Win32 notification-area icon on the GPUI message thread. Its hidden helper window handles tray activation, a native Open/Capture/Stop/Quit menu and Explorer's TaskbarCreated event. The icon uses EXE resource 1. GPUI retains its hidden main window, so the hotkey and LAN worker remain active. Explorer restart re-adds the icon; failure brings the window back. Tray creation failure also shows the window instead of leaving an inaccessible process.

The custom Close/minimize buttons and native window-close callback hide the window without changing sharing or cleanup state. Explicit Quit signals `State::closed`; the UI polling task removes the window, the worker cancels, and exit cleanup runs. Capture temporarily hides the window and restores it for sharing afterward.

`startup` reads and edits only `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Snip2Phone`. There is no default registration. A checked option writes the quoted absolute current EXE path plus `--background`; disabling removes only that value. The checkbox reflects the actual registry entry, with errors shown in the UI. No startup JSON flag can drift from the registration.

Subsequent non-image launches look up the existing tray helper and request Open instead of starting another hotkey listener. Explicit `--background` relaunches leave an existing instance hidden. Diagnostic `--image` launches remain separate.

## Release/update lifecycle

`updater` uses a blocking reqwest client on its own worker thread, semver comparisons, SHA-256 verification and atomic tempfile staging. State/UI updates hold the view mutex only around small state changes. Stable GitHub assets are selected by exact version, architecture and installation kind. The worker never installs a running share. Exit handling runs after the GPUI thread and sharing worker finish: portable copies use self-replace, installed copies launch a copied MSI helper that waits for the parent process before invoking Windows Installer. A ready payload/target/hash manifest supports restarting after interruption. See [Releasing](RELEASING.md).

The tag-triggered release workflow stamps the build checkout's Cargo manifest/lock, embeds Windows VERSIONINFO and builds a WiX per-user MSI with a stable UpgradeCode. Both installation formats are published together with checksums only after build/test/version validation.
