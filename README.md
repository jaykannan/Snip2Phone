<p align="center"><img src="assets/banner.svg" alt="Snip2Phone — Capture. Scan. Share." width="100%"></p>

# Snip2Phone

Capture on your Windows PC, scan a QR code, and open the image on your phone. Send images, videos and text back to your computer, too. Both devices use your existing local network; internet access is optional.

[Download the latest release](https://github.com/jaykannan/Snip2Phone/releases/latest) · [User guide](docs/USAGE.md) · [Roadmap](docs/ROADMAP.md)

## Privacy first

Snip2Phone offers a privacy-focused way to share between phone and PC over your own LAN, without requiring Microsoft Phone Link, iCloud, a cloud account or a companion phone app. Local transfers go directly between your devices; cloud-folder sharing is an optional fallback you choose explicitly. Use a trusted network: LAN sharing currently uses unencrypted HTTP.

The same browser-and-QR approach is a viable direction for a **Linux desktop UI**, bringing local phone sharing to Linux without those service dependencies. The Linux UI is planned; Windows currently provides the full interface. See [platform support](docs/PLATFORM_SUPPORT.md).

## Get started

1. Install the Windows x64 MSI, or run the portable EXE. Open Snip2Phone from the system tray.
2. Keep your phone and PC on the same network.
3. Choose Screen, Rectangle or Window, then press **Capture** or **Ctrl+Alt+Print Screen**.
4. Scan the QR. If the friendly `.local` hostname does not resolve, select **IP address**.
5. Download the image or touch and hold it to save/share. The app indicates when the phone has opened it.

Windows releases are currently unsigned, so Windows may display a publisher or reputation warning. Release builds support verified background updates and show release notes in the app.

## Two capture modes

- **Snip2Phone:** capture the monitor under your mouse, a rectangle or a window. Enable **All screens** for every monitor. Customize the hotkey, including Windows/Super combinations.
- **Tool2Phone:** select this mode and use Windows’ normal **Win+Shift+S**. A new clipboard image within 30 seconds starts sharing without taking over the Windows shortcut. Escape cancels.

Both modes offer a native Windows QR notification and retain the QR in the main window. Windows notification settings control banner display. The tray icon is mint for Snip2Phone and amber for Tool2Phone; your last mode is remembered.

## Sharing options

- **Phone → PC:** upload from any sharing page, or choose **Receive from phone** without capturing first. Destinations are configurable: Downloads for Snip2Phone and Screenshots for Tool2Phone by default. Received files are retained.
- **Cloud fallback:** select **I can’t reach this on LAN** below the QR, save into an existing OneDrive, Google Drive or iCloud sync folder, and paste its provider sharing link. Cloud sharing is always an explicit choice.
- **Idle timeout:** sharing stops after **5 minutes without activity** and returns to capture. Change or disable it under **Sharing timeout**. Phone activity restarts it; active uploads finish first and standby time counts.
- **Cleanup:** deletion options default on, but file cleanup waits for image-open confirmation. Original input files are preserved. See the [user guide](docs/USAGE.md) for cloud-copy and deletion details.
- **Background operation:** closing the window hides it to the tray; **Quit** exits. **Start with Windows** is optional and off by default. Activity logs are collapsed by default.

Use a trusted network: the local HTTP page is reachable by devices that can access the server. See [security details](docs/SECURITY.md). Windows is the current full-featured target; Linux/macOS parity is planned.

## Development

Requires Rust stable; Windows builds also need MSVC C++ tools and the Windows SDK.

```sh
cargo build --release
```

See [contributing](CONTRIBUTING.md), [architecture](docs/ARCHITECTURE.md), [platform support](docs/PLATFORM_SUPPORT.md), [Windows testing](docs/WINDOWS_TESTING.md) and [release documentation](docs/RELEASING.md). Coding agents should read [AGENTS.md](AGENTS.md).

## Contributors

- [JayKannan](https://github.com/jaykannan) — author and maintainer.
- [OpenAI Codex](https://openai.com/codex/) — AI-assisted implementation and documentation.

## License

[MIT](LICENSE).
