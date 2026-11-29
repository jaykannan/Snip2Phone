<p align="center"><img src="assets/banner.svg" alt="Snip2Phone — Capture. Scan. Share." width="100%"></p>

# Snip2Phone

Capture a screen, rectangle or window and scan a QR code to open the image on your phone. Windows uses a GPU-rendered Rust GPUI interface with progress, activity logs and configurable shortcuts.

## Sharing

1. Keep the computer and phone on the same local network. Internet access is optional.
2. Choose Screen, Rectangle or Window and press Capture or **Ctrl+Alt+Print Screen**. The app minimizes before capture and restores afterward. Escape or right-click cancels a selection.
3. Scan the QR. The friendly address uses `snip2phone.local:8080`, with name-conflict handling. Select **IP address** if your phone or router cannot resolve `.local` names.
4. The app shows **Image opened on phone** after a remote browser loads the image in a visible tab. Touch and hold the image for browser save/share actions, or use Download image to save the PNG. Sharing stays available until Stop, Quit or the post-open timeout.

Screen mode captures the monitor under the mouse when triggered. **All screens** combines the full monitor layout, including displays with negative coordinates. Rectangle selections can cross displays. **Change hotkey** accepts Ctrl, Alt, Shift and Windows/Super combinations and reports conflicts. Shortcuts are saved under `%LOCALAPPDATA%\Snip2Phone\hotkey.json`.

## Windows tray and startup

Normal launches start in the Windows notification area (system tray). Click the Snip2Phone icon to open its window; right-click for Open, Capture screenshot, Stop sharing or Quit. Windows may place the icon in the hidden-icons overflow. The capture shortcut stays active in the background, and completing a capture opens the window to offer its QR.

Close, minimize and Alt+F4 hide the window to the tray while sharing continues. **Quit Snip2Phone** in the tray menu or the app exits and runs cleanup. If the tray icon cannot be created, the window stays accessible through the taskbar.

**Start with Windows** is unchecked by default. Checking it registers only this app under the current user's Windows sign-in startup entries; unchecking removes that entry. It uses the current EXE location, so keep the EXE in a stable folder. No administrator rights are needed. Windows or organization startup policy may still prevent launch. Launching again reopens an existing tray instance. Use `snip2phone.exe --show` to launch with the window open; `--background` explicitly starts hidden. `--image path` opens the sharing window unless `--background` is supplied.

## Explicit cloud fallback

Only select **I can’t reach this on LAN** below the QR when you want to switch to cloud sharing. A failed connection or elapsed waiting time never triggers a cloud copy automatically. Choosing a folder in settings alone does not copy an image.

Choose a folder managed by your existing OneDrive, Google Drive or iCloud desktop sync client. That client handles account sign-in and uploads. Snip2Phone saves a uniquely named PNG copy there only after the fallback button is selected. Wait for sync to complete.

Paste an actual provider sharing link using **Paste shared folder link** to reuse a shared folder, or **Show saved screenshot**, use your provider's Copy link action, and **Paste image link** for that image. The QR contains the supplied HTTPS link. A folder link opens the folder; an image link opens the image. Provider sharing permissions and sign-in still apply. A local path cannot be converted into a public link automatically. Native account sign-in and upload-completion tracking are not implemented.

## Cleanup

Both cleanup checkboxes are enabled by default for new settings; existing saved choices are respected. The activity log starts collapsed and can be expanded at any time.

- **Delete opened copies when app quits** removes current-session app-created copies on a normal Quit, after opening has been confirmed.
- **Delete screenshot after timeout** ends LAN sharing and deletes app-created cloud copies after 1, 5, 15 or 60 minutes. The timer starts after opening is confirmed and runs while the app is open. The default is 15 minutes. Changing the options also applies to copies from the current session.

LAN confirmation uses a per-session browser callback after the image loads in a visible tab; host-local checks do not count as a phone. This confirms browser delivery, not a completed save. Cloud-provider pages cannot call back, so use **I’ve opened the image on my phone** after opening the cloud image. Until then, cloud copies are kept even on Quit.

Original files passed with `--image` are always preserved. Deleting a synced copy can delete its cloud version through the sync client. Copies left after an unchecked Quit, crash or forced termination are not cleaned on a future launch. The provider controls recycle-bin retention, syncing and remote deletion.

Settings, including a supplied shared folder link, are stored locally in `%LOCALAPPDATA%\Snip2Phone\sharing.json`. Activity logs start hidden, stay in memory and exclude image contents and provider links.

## Windows installation and self-updates

Tagged stable releases publish a per-user MSI installer and a portable EXE. Release builds check GitHub releases in the background, verifies the download against GitHub’s SHA-256 digest, and applies a finished update when you Quit. Closing to the tray keeps the current version running. **Install and restart** is available after sharing stops. A small version indicator appears in the title bar when an update is available. Click it to read that version’s GitHub release notes inside the app, with a link to the exact release page. Notes stay available with staged updates after restart. The Updates panel also offers manual checks, release notes and an automatic-download checkbox.

MSI installations update through Windows Installer; portable copies use Rust’s `self-replace` to keep their existing location. Debug builds do not make online update checks or apply staged updates, and leave release-build preferences untouched. The release tag supplies the app, EXE and MSI versions. See [release workflow, versioning and updater details](docs/RELEASING.md). Artifacts are currently unsigned; actual two-version upgrade/rollback testing remains required before broad distribution.

## Build and run

Install Rust stable and, on Windows, the MSVC C++ build tools and Windows SDK.

```sh
cargo build --release
cargo test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Run `target/release/snip2phone.exe` on Windows, or use `--image path/to/sample.png` to share an existing PNG/JPEG. The usage is `snip2phone [--image path] [--show] [--background]`.

Windows is the current interactive target. Linux and macOS retain capture/hotkey and LAN code but have no graphical sharing/fallback controls; see [platform support](docs/PLATFORM_SUPPORT.md). Linux native capture requires desktop build libraries such as PipeWire, XKB, Wayland, GBM/EGL and Xtst development packages. CI runs only for version-tag pushes, using the Windows release workflow.

The app does not change Wi-Fi settings or implement a captive portal. LAN HTTP is unauthenticated and available to devices able to reach the selected IPv4 interface on port 8080 during sharing. Use a trusted network. Windows attempts scoped temporary firewall rules for TCP 8080 and mDNS UDP 5353; Windows permissions can prevent adding them.

See [Windows testing](docs/WINDOWS_TESTING.md), [architecture](docs/ARCHITECTURE.md), [security](docs/SECURITY.md) and [roadmap](docs/ROADMAP.md).

## License

MIT; see [LICENSE](LICENSE).
