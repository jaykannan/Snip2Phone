# Roadmap

## MVP blockers

- [ ] Linux hotspot teardown is tied to the exact NetworkManager connection created (not a global profile name).
- [ ] Discover hotspot gateway/interface dynamically; bind HTTP only to it.
- [ ] Reliable shutdown on errors and process termination.
- [ ] Desktop QR window with SSID, URL, explicit stop, and status; do not expose credentials in logs.
- [ ] Support selectable screen regions and multiple displays.
- [ ] Verify Wi-Fi join and download on iOS and Android.

## Cross-platform work

- [ ] Windows hotspot backend (document supported Windows versions, permissions, adapter requirements).
- [ ] macOS Internet Sharing/backend feasibility and user-consent flow.
- [ ] Per-platform CI, signed/notarized packages, and install/uninstall docs.
- [ ] Backend traits so OS-specific network code does not leak into the core.

## Captive portal behavior

- [ ] Investigate Apple's and Android's current captive network assistant detection and user experience.
- [ ] Design best-effort detection/landing without claiming HTTPS interception; provide manual URL fallback.
- [ ] Document limits and test matrix by OS version/device.

## Quality

- [ ] Unit tests for QR escaping, randomized credentials, image handling, and lifecycle.
- [ ] Integration tests for HTTP preview/download and teardown.
- [ ] Dependency/security audit, accessibility review, and privacy review.
