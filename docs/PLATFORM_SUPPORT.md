<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Platform support

| Capability | Windows | Linux / macOS |
|---|---|---|
| Interactive GPUI window, QR and activity | Implemented | No GUI |
| Configurable global hotkey | Native Windows API; Ctrl/Alt/Shift/Win supported | Fixed rdev shortcut; permissions vary |
| Screen under pointer / all monitors | Implemented with xcap | Shared xcap path; device testing pending |
| Rectangle / window picker | Windows overlay | Not implemented |
| Existing-LAN image server and mDNS | Implemented | Shared code; device testing pending |
| Explicit synced-folder cloud UI | Implemented | No interactive controls |
| Cleanup | Current-session owned copies and LAN timeout | Shared code; no settings GUI |

Windows x64 is the current usable desktop target. Builds alone do not establish cross-platform functionality. Linux requires screenshot/input desktop libraries and suitable X11/Wayland permissions. macOS requires Screen Recording and Accessibility/Input Monitoring permissions. Neither has had a verified device run.

The application contains no Wi-Fi tethering or captive-portal backend. Cloud account sign-in is handled by the installed sync client. Native provider OAuth and remote deletion tracking are not implemented.

A privacy-focused Linux desktop UI is planned as an extension of the shared LAN server, QR/mobile page and phone-to-PC transfer infrastructure. It would offer direct local sharing without a Phone Link or iCloud dependency. No Linux GUI is currently shipped; see the [roadmap](ROADMAP.md) for scope and verification requirements.
