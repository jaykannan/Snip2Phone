<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Roadmap

The app now shares over the existing LAN, offers an mDNS hostname with an IP QR fallback, and switches to a synced-folder route only through the explicit below-QR button. The user reported the earlier LAN flow appeared to work. Windows GPUI capture modes, configurable shortcuts and multi-monitor composition are implemented.

Remaining verification and improvements:

- Physical Android/iPhone scans of hostname and IP QR, including multicast-blocking routers, guest networks and client isolation.
- Real OneDrive, Google Drive and iCloud sync, provider sharing links, permissions, deletion propagation and recycle-bin retention.
- Firewall setup for a standard Windows user, VPN/multiple-adapter selection and network changes mid-session.
- Mixed-DPI physical multi-monitor rectangle/window capture, keyboard navigation and accessibility.
- Per-session access tokens and acknowledged download completion; the current browser callback confirms image display only.
- Persisted cleanup scheduling if users need deadlines to survive app closure or crashes.
- Native cloud account authorization/upload tracking if the folder workflow proves insufficient.
- Linux/macOS UI parity, Authenticode signing, two-version MSI/portable upgrade and rollback validation, and dependency audit.

## Future Linux and macOS feature parity

Build the full Windows experience on Linux and macOS in a future phase: polished UI and QR display, rectangle/window and multi-monitor capture, configurable shortcuts, tray/menu-bar background operation, opt-in login startup, LAN discovery, synced-folder fallback and safe cleanup. Respect each platform's screenshot, input and startup permissions. Current Windows support should remain the acceptance target until physical testing establishes parity.

Windows now has a tag-triggered MSI/portable release workflow and a background self-updater. Remaining distribution work includes signed release artifacts, real published upgrade/rollback testing, and extending update packaging to future Linux/macOS builds.
