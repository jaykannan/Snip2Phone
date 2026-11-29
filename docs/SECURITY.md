<p><a href="../README.md"><img src="../assets/snip2phone.svg" width="48" height="48" alt="Snip2Phone"></a></p>

# Security and privacy

LAN captures are held in RAM and served as unauthenticated HTTP on the selected IPv4 interface, TCP 8080. Anyone who can reach the server while sharing can request the image. Use a trusted network. mDNS advertises the hostname and HTTP service on that LAN. A future per-session access token remains desirable.

Cloud sharing requires an explicit click below the LAN QR. Configuring a synced folder, failing discovery or waiting for a phone never starts an upload. Only that action writes a PNG copy into the chosen directory. The installed cloud client controls account access, syncing, provider retention and sharing permissions.

Provider HTTPS links are user supplied and may grant access to an image or shared folder. They are displayed and encoded into the QR; a saved folder link is stored in plaintext in the per-user settings JSON. Do not expose that settings file or QR. Links and image contents are excluded from the in-memory activity log.

Both cleanup options default on for new settings. Cleanup waits for image-open confirmation. LAN confirmation requires a remote browser callback bound to the current session; a local request does not count. This is a browser report, not proof of phone identity or successful saving. Cloud confirmation is manual because provider pages cannot report back. Unopened cloud copies survive quitting. Selected exit cleanup deletes only exact opened app-created copies tracked during the running session. Selected timeout cleanup runs while open, stops LAN sharing, and deletes tracked copies after their deadline, measured from the first confirmed opening. Source files are preserved. Normal deletion is not secure erasure and can propagate through a sync provider. The app cannot guarantee remote deletion, recycle-bin removal, or cleanup after a crash/forced termination.

Windows attempts temporary inbound rules scoped to the app, local subnet, selected address and required ports. Rules are removed through RAII; denied permissions are logged. Test phone access with the actual firewall configuration. No broad firewall disable, Wi-Fi configuration change or network interception is performed.

Before distribution: add per-session access tokens, validate phone download completion, audit dependencies and packaging, test mixed-DPI capture, and review accessibility and provider link handling.

Windows startup is opt-in and per user. The application writes only its named Run entry when the checkbox changes. Normal startup and checking status do not create an entry. Close hides to tray; sharing and cleanup timers continue until Quit.

Windows update checks contact the fixed public GitHub release API with the app version as User-Agent; no screenshot or cloud link is transmitted. Downloads are restricted to repository-owned versioned HTTPS release URLs, capped in size and checked against GitHub's SHA-256 digest before staging and again before use. That protects transport/artifact integrity relative to GitHub; independent publisher authentication/code signing is not configured. Offline/rate-limit failures leave normal sharing available. A completed update applies only after sharing/UI shutdown; an MSI helper runs from a distinct cache copy and cannot delete the installed app when passed malformed helper arguments. MSI real-uninstall cleanup is limited to the app's named startup value. Update manifests and installer/failure logs persist locally under the per-user updates directory.
