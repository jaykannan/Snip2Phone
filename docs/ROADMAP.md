# Roadmap

## Handoff on 27 November 2026

Windows phone sharing is still unresolved. The user reported that it did not work. Host-local HTTP tests and a rendered window do not establish that a phone can join, receive an address, reach the image page, or download successfully.

### Current implementation

- Windows Mobile Hotspot uses an internet-connected upstream profile and existing hotspot credentials. An app-started hotspot is stopped after sharing. An already active hotspot stays on.
- The image server binds the discovered hotspot address, tries HTTP port 80, and also serves port 8080.
- Android and Apple HTTP probe paths redirect to the image page when requests reach this server. Automatic discovery routing is absent.
- The Windows interface now uses GPUI 0.2.2 with custom controls, Wi-Fi/page QR modes, and an in-memory activity log.
- Windows reports associated-device counts and upstream connectivity. These are separate from successful phone internet access and image delivery.
- Temporary scoped inbound firewall rules are attempted. The local test could not add the rule because administrator rights were unavailable.

### Investigate first

- [ ] Reproduce with one identified Android or iPhone model and OS version. Record the exact join error, address assignment, internet status, and whether the local image URL opens.
- [ ] Separate Wi-Fi association, DHCP, DNS, internet forwarding, firewall access, HTTP page load, and PNG download in the diagnostics. Avoid reporting success for later stages based on earlier ones.
- [ ] Validate Windows ICS forwarding from the phone. Review upstream selection when VPNs or virtual adapters are present and when a hotspot is already active.
- [ ] Provide a clear administrator-assisted firewall setup with an explicit Windows consent prompt, a rule restricted to the app and hotspot subnet, and verified cleanup. Preserve unrelated firewall rules.
- [ ] Check 2.4 GHz compatibility, hotspot authentication mode, and QR credential round-tripping before attributing a failed join to internet access.
- [ ] Verify logs keep updating during download and teardown. Keep errors visible after cleanup.

### Captive portal ideas

- [ ] Keep the Wi-Fi QR followed by the image-page QR as the direct connection path.
- [ ] Determine whether Windows ICS can advertise a captive-portal API through DHCP option 114. The current tethering API integration does not configure DHCP or DNS discovery.
- [ ] If automatic pop-up discovery requires a separate network component, evaluate selective HTTP probe redirection or a configurable access point. Document administrator/driver requirements before implementing that component.
- [ ] Preserve upstream internet access while evaluating portal discovery. Test Android HTTPS validation, Private DNS, iPhone captive-network behavior, and VPN interactions.
- [ ] Show the image landing page in the captive assistant when discovery actually reaches the local server. Test saving from the assistant and from the normal browser.

### GPUI follow-up

- [ ] The new idle window renders on Windows. Validate the new QR views with sample credentials, QR scanning, tab switching, Stop, close, keyboard navigation, display scaling, and resizing.
- [ ] Exercise the whole capture-to-phone flow through the GPUI controls. The earlier live hotspot checks used the previous window implementation.
- [ ] Preserve a user's position in the activity log when new events arrive and they are reading older entries.
- [ ] Check loading/error presentation and recovery without restarting the application.

## Remaining product work

- [ ] Selectable screen regions and multiple displays.
- [ ] Per-session image access token and acknowledged download completion.
- [ ] Reliable cleanup after failed startup, denied permissions, adapter removal, and forced termination.
- [ ] Dynamic Linux hotspot address discovery and physical Linux device testing.
- [ ] macOS Internet Sharing feasibility and implementation.
- [ ] Installer/signing, dependency audit, and accessibility review.
