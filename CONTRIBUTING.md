# Contributing

Thanks for improving Snip2Phone. The project is an early prototype; clearly distinguish implemented features from proposals and preserve the user's network state.

## Before a change

- Read [README](README.md), [platform support](docs/PLATFORM_SUPPORT.md), [security](docs/SECURITY.md), and [testing](docs/TESTING.md).
- Keep platform network operations isolated and use uniquely identified temporary profiles. Do not terminate unrelated Wi-Fi connections.
- Never log, commit, or persist a real hotspot password, QR payload, or captured image.
- Avoid DNS/TLS interception or unsolicited forwarding. Ask for consent before network changes.

## Quality gate

Run `cargo fmt --check`, `cargo test`, and `cargo clippy --all-targets -- -D warnings`. For screen-capture changes, run a build with default features. For network lifecycle changes, verify teardown on the corresponding physical OS/adapter, and update the platform matrix with real results.

## Pull requests

Describe behavior changes, platform/API assumptions, manual verification, remaining limitations, and any security implications. Do not state that a phone or captive-portal flow was tested unless it was.
