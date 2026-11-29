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
