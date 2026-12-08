<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Windows x64 testing

Install Rust stable for `x86_64-pc-windows-msvc` and Visual Studio C++ build tools with the Windows SDK. In a developer terminal run the build/check commands in [Testing](TESTING.md). The executable is `target\release\snip2phone.exe`.

Run `snip2phone.exe --image C:\path\sample.png` for a generated sample, or run without arguments to test capture. The default shortcut is Ctrl+Alt+Print Screen. Change hotkey accepts Windows/Super modifiers and saves to `%LOCALAPPDATA%\Snip2Phone\hotkey.json`.

The 28 November 2026 hotkey/multi-monitor update passed 16 tests, formatting and Clippy. UI checks verified mode icons, the All screens toggle, shortcut recording/cancellation/persistence/conflict handling, and selector activation. Host-local HTTP delivery and automatic download-request shutdown were checked. Physical mixed-DPI capture and phone-side delivery were not established by these checks. The user separately reported the LAN-first path appeared to work.

For the hostname/cloud/cleanup update follow [Testing](TESTING.md), checking both hostname and IP QR on a real phone. Standard-user firewall permission may prevent adding the temporary inbound rules; check Windows firewall access without disabling it.

Use an isolated settings profile and folder for cleanup checks. Verify the below-QR cloud button, folder picker cancellation, supplied provider links, saved-copy deletion and original-file preservation. Test provider synchronization separately from local copying. See [Security](SECURITY.md) for cleanup and link-storage limitations.

The build can emit an upstream `proc-macro-error2` future-compatibility warning. Record Windows version, phone OS, router isolation/multicast behavior, provider and actual page/download outcome. Exclude private screenshots and sharing links from reports.

## Hostname, cloud and cleanup verification

The 28 November update passed all 16 current tests, formatting and Clippy with warnings denied, and the Windows release was rebuilt. Cleanup tests verify that originals survive, disabled cleanup preserves copies, close cleanup deletes owned copies, and expired copies are removed. UI-state tests prevent a cloud link from replacing a LAN QR without an active cloud share.

A generated PNG and isolated settings/folder under `target` were used for live checks. The hostname resolved locally and served the PNG with HTTP 200. The sync-test folder stayed empty before the explicit below-QR fallback click; afterward exactly one generated PNG appeared and the supplied HTTPS folder-link QR was rendered. Both cleanup checkboxes were visible. Closing with cleanup unchecked preserved the generated copy. No actual provider upload or phone scan was performed.

## Windows tray and startup verification on 28 November 2026

The release passed 22 tests, formatting and Clippy with warnings denied. New tests cover quoting a startup executable path containing spaces and dispatching Open/Capture/Stop/Quit as separate tray actions. These tests do not enable Windows startup.

With an isolated settings profile and generated sample PNG, a background launch exposed no main window and served the PNG over LAN. `--show` reopened the running tray instance. Clicking Close hid the window while HTTP image delivery remained available. Alt+F4 also hid the window and retained the same process. The settings panel showed Start with Windows unchecked, both cleanup controls checked and Activity collapsed. Explicit Quit removed the window, ended the process and stopped the LAN share. The real per-user startup entry was absent before and after testing.

Actual Windows sign-in launch, the right-click tray menu and Explorer restart recovery still need device verification. Startup opt-in was not enabled during this check.

## Release/updater validation on 29 November 2026

The Windows release passed 28 Rust tests (the network smoke test is ignored by default), formatting and Clippy with warnings denied. The live Rust GitHub API test was run separately and passed, reporting no newer compatible release. Both Python version-stamping tests passed, including rejection of non-stable/non-ASCII/overflowing versions and preservation of dependency versions.

WiX 5.0.2 built the current 0.1.0 per-user MSI. Read-only validation checked the EXE version strings and numeric fields, MSI ProductVersion, embedded EXE File table version, per-user scope, stable UpgradeCode and uninstall-only startup cleanup condition. An isolated copy was stamped v0.2.0, rebuilt and packaged; its EXE/MSI/payload versions all matched 0.2.0. The normal local build remains 0.1.0.

No MSI was installed and no running app binary was self-updated during these checks. Real first-install, two-version MSI/portable update, rollback and restart require a disposable Windows VM and real published assets. See [release instructions](RELEASING.md).

Debug-update policy was checked with debug assertions enabled: all 30 applicable tests passed, including a regression proving the updater cannot construct its HTTP client, enable automatic checks, restore pending installs or request an update restart. The regular release configuration also passed its 30 applicable tests; the public-network test remains opt-in.

## Development/installed session isolation

Both release and debug-assertion configurations passed 33 applicable tests (one public-network test remains opt-in). New tests cover separate installed/development/portable ownership, distinct settings/tray/hostname identities across executable paths, startup ownership rejection, local-port selection and explicit session hotkey opt-in. Release Clippy and the EXE build passed.

A read-only `--session-info` check on the local release EXE detected the actual installed v0.2.0, selected its own Portable profile, and left global shortcuts off. The installed EXE hash, existing running process and startup entry were unchanged before/after that check. The installed app was not launched, stopped, updated or reconfigured. No screen-capture UI automation was used.

For local development use `cargo run`: the Dev window/profile automatically registers Ctrl+Shift+Print Screen, while the release default remains Ctrl+Alt+Print Screen. Custom bindings are saved separately. Confirm the installed release remains functional while the isolated session uses its own QR/port. Actual concurrent phone/multicast discovery still needs device verification.

The user confirmed on 29 November 2026 that the local hostname opens successfully on their phone. The specific phone/OS and network configuration were not recorded; this establishes a working phone-side hostname flow on that setup, not universal multicast compatibility.

## Tool2Phone verification

Automated coverage checks shortcut/clipboard sequence correlation, expiry at 30 seconds, sequence wraparound, cancellation/consumption, clipboard bitmap conversion and malformed-header rejection, popup expiry, replacement/coalescing of Tool2Phone images, and preservation of ordinary capture sessions. These checks do not install hooks, read/write the real clipboard, take screenshots or modify installed app preferences.

Both release and debug-assertion test configurations passed 41 tests, with the public GitHub API test left ignored. Windows release Clippy with warnings denied and the EXE build passed. The real shortcut/clipboard/popup interaction and phone scan have not yet been manually exercised for this feature.

Manual device checks still required:

1. Launch a local EXE with `--show --enable-tool2phone`, select **Tool2Phone** in the top mode switch, and confirm the panel reports listener readiness. If a newer installed app owns the listener, quit it explicitly before testing the local copy; the app never takes over another listener.
2. Win+Shift+S, select a region, and confirm one native Windows QR toast appears without opening/focusing the full main window. Scan from the phone and confirm the opened indication and existing phone page/download behavior.
3. Copy an image without that shortcut, copy text after the shortcut, cancel selection with Escape, and wait beyond 30 seconds before copying an image. None should produce a share. A clipboard image already present before the shortcut must not be reused.
4. Confirm Windows dismisses the banner according to its notification settings, and the app removes the toast/history entry at 45 seconds after QR readiness. Dismissing it must not stop sharing; the tray reopens the full QR/options, where Stop sharing ends the share. Repeat with a new snip while Tool2Phone is sharing and confirm replacement; ordinary capture/sharing should not be interrupted.
5. Repeat captures on each monitor, including negative coordinates and mixed DPI. Check that Windows chooses its configured notification location and that the entire QR remains visible, without keyboard-focus theft or a duplicate listener from a debug/portable copy.
6. Check Snipping Tool auto-save on/off and a redirected Screenshots folder: clipboard sharing should work in both cases, without deleting or modifying originals.

Mode checks: select Tool2Phone and confirm the title, Win+Shift+S instructions, live listening/snipping/sharing status and tray action change together. Native capture modes, All screens and custom-hotkey controls should be hidden. Restart to confirm the mode persists. Stop sharing before switching back; native capture preferences must be restored. Switching modes cancels any pending clipboard match/decoding.

Passive input regression: verify Windows Snipping Tool opens normally with Win+Shift+S while Tool2Phone is selected, both with the app focused and in the tray. The listener samples only the shortcut/modifier and Escape key states every 10 ms (no keyboard hook, Raw Input or shortcut registration). The normal capture hotkey is unregistered in Tool2Phone mode and restored when switching back. An attempted native Win+Shift+S binding must be rejected. Automated tests cover both Win/Shift sides, complete-chord requirements, key-repeat suppression, extra Ctrl/Alt exclusion and Escape. Real Windows shortcut behavior still requires the manual keypress check.

After the user reported that Win+Shift+S opened Windows Snipping Tool but the UI stayed Listening, the Raw Input detector was replaced by passive key-state sampling. Read-only inspection found PNG, DIBV5, DIB and bitmap formats on the clipboard. The UI now shows the matched shortcut, image receipt/decoding, timeout and decoding errors, with Activity entries for each stage. This does not establish a successful real-device shortcut-to-phone flow; retry on the rebuilt EXE is still required.

## Native Windows QR toast

Tray mode colors: the embedded mint icon (resource 1) represents Snip2Phone; the amber icon (resource 2) represents Tool2Phone. A native tray-window timer updates the icon/tooltip even while the GPUI window is hidden, and Explorer restart recovery reads the current mode. Verify both colors manually, then quit/relaunch in each mode to confirm restoration. A regression test writes and replaces an existing settings file in both directions and confirms the last mode and other preferences survive reload. The release passed 45 tests, Clippy and the EXE build after this change.

The user confirmed shortcut capture/sharing works, then reported Snipping Tool covering the custom popup. The custom GPUI popup was replaced with a native ToastGeneric notification containing an uncropped square QR. Its banner placement, stacking and duration are controlled by Windows; the app enforces 45-second expiry and removes its history entry on stop/quit. The QR stays in the main window.

The user subsequently reported no banner and no Tool2Phone entry in Win+N. Delivery now starts its 45-second lifetime at QR readiness (rather than before encoding/server startup), supports both capture modes, and can be rearmed with **Show QR in Windows notification**. Sender setup includes the shortcut ToastActivatorCLSID, per-user COM local-server registration and a live activation class factory. Popup suppression is explicitly false and priority is High. Native failures appear separately from clipboard progress, with a Windows notification settings link.

Validation: 52 release tests passed (one public-network test ignored), including readiness/deadline/resend checks for both capture modes. Release Clippy with warnings denied and the Windows EXE build passed. The isolated `--test-qr-notification` helper exited 0, recorded one toast in Windows history, and exercised native COM activation back into the app. Windows reported presentation state 5 (accepts notifications), popup suppression false and High priority. Per-user sender/COM registrations and notification shortcuts matched their pre-test state afterward. The installed app and startup preferences were not modified. History/COM success does not establish that a visible banner appeared; real capture-to-banner display, scan, click, stacking and notification policy still require visual verification.

Manual checks: in each mode capture a snip, confirm a QR banner appears and Win+N contains it, scan it on the phone, and click it to open the app. Let the notification expire, then resend from the main window. Test slow capture/readiness, hostname/IP switching, stop/quit cleanup, and disabled notifications/Do Not Disturb without changing system settings automatically. The sample helper uses a separate sender identity and does not capture the screen or start a LAN share.


## Phone-to-computer transfers

The LAN page now supports file uploads and UTF-8 text in both modes. Receive from phone starts a receive-only QR without screen capture. Windows Known Folders supply the default Downloads / Screenshots destinations, with independent configurable overrides in Phone → computer. Files are committed with unique names, preserved byte-for-byte, and excluded from screenshot cleanup.

Automated loopback HTTP checks cover both mode-specific destinations, image/video/text receipts, Unicode content, hidden outgoing UI in receive-only mode, and retention after cleanup. Additional checks cover path/extension sanitizing, cross-origin/unknown-host requests, missing tokens, limits, concurrent slots, server stop cancellation, and incomplete transfer cleanup. The browser JavaScript passes Node syntax checking. Tests use temporary folders and do not write to personal Downloads/Screenshots.

Manual checks: select each mode, configure or reset its receive directory, click Receive from phone, scan the QR and send a photo, a real video and a text note. Confirm progress and receipts on the phone, the last receipt/reveal action on the PC, exact destination and retained files after Quit/restart. Repeat from a normal outgoing screenshot page to check both directions together. Test phone paste/drag-and-drop where supported, redirected Windows folders, low disk/permission failures and a stopped transfer. Receive-only sessions should show no screenshot preview/download and should not offer cloud fallback.

Validation: 50 release tests passed (one public-network test ignored), including a separate repeat with a 3 MB video payload in both modes to verify uploads bypass the usual 2 MB extractor limit. Release Clippy with warnings denied, browser JavaScript syntax checks and the rebuilt Windows EXE passed. Real phone photo/video picking and transfer still need manual verification.

## Resume and idle sharing

Regression checks cover quiet tray recovery without a show-window request, migration/persistence/bounds for idle settings, expiry before any phone opens the image, activity renewal, disabled expiry, active-upload deferral and clearing the sharing UI for another capture. The idle policy is independent from post-open file deletion.

Manual checks: hide the app to the tray, suspend/resume Windows and confirm it remains hidden and the tray icon is reachable; repeat after restarting Explorer. Set Sharing timeout to 1 minute, capture but do not scan, then verify the server stops, the QR disappears and capture is available. Repeat in Tool2Phone and receive-only mode, with a phone request before expiry and an upload spanning the deadline. Suspend beyond the deadline and check expiry after resume. Disable the option and confirm sharing remains available. Cloud timeout closes the local UI without promising to revoke a provider URL or delete an unopened copy. Standby itself is not triggered by automated tests.

Validation: 54 release tests passed (one network test ignored), release Clippy with warnings denied passed, and the Windows EXE rebuilt successfully. Visual standby/resume behavior remains a manual check.
