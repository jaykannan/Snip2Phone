# Security and privacy notes

## Current behavior

- Screenshot image data is held in RAM while the share runs; this prototype does not persist or upload it.
- Random Wi-Fi credentials are passed to NetworkManager and placed into the Wi-Fi QR data. Anyone who can scan/read that QR can join the temporary network.
- The HTTP server currently binds all IPv4 interfaces on port 8080, rather than only the hotspot interface. The screenshot may therefore be reachable from the host's other networks/firewall scope while active.
- The share has no authentication token; local-network reachability is sufficient to fetch the image.
- A download request (not verified successful save) schedules teardown after three seconds.

## Before production

- Bind only to the hotspot interface and discover its address instead of assuming `10.42.0.1`.
- Use an unguessable session URL/token and appropriate firewall rules; consider client isolation and prevent unintended internet forwarding.
- Ensure credentials and images never appear in logs, crash reports, telemetry, or persistent temporary files.
- Ensure all failure paths and SIGINT/SIGTERM shut down the server and hotspot; restore the user's original Wi-Fi state.
- Validate the download response/acknowledgement model and teardown timing against iOS and Android.
- Do not implement blanket DNS/TLS interception. Captive network assistants use platform-specific behavior and HTTPS; design an explicit, consentful local landing flow.
- Audit dependency updates, release artifacts, Windows/macOS permissions, and threat model before distribution.
