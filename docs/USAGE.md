# Using Snip2Phone

Detailed Windows capture, sharing and cleanup options. See the [README](../README.md) for installation and a quick start.

## Privacy and local sharing

The default approach keeps shared images, videos and text on the direct LAN path between your phone and computer. It requires neither Microsoft Phone Link nor iCloud, a cloud account, or a companion app on the phone: the phone uses its browser. Internet access is optional for local transfers. Release update checks contact GitHub independently; screenshot contents and sharing links are not sent to the update service.

Cloud-folder sharing is an explicit fallback. Selecting it lets your chosen sync client upload the app-created copy, subject to that provider's permissions, retention and deletion behavior.

Privacy depends on the network as well as the app. The LAN server uses unencrypted HTTP and is reachable by devices with network access to it. Its upload session token is not a device login. Use a trusted private network, stop sharing when finished, and keep idle expiry enabled where appropriate. See [security details](SECURITY.md).

## Sharing

1. Keep the computer and phone on the same local network. Internet access is optional.
2. Choose Screen, Rectangle or Window and press Capture or **Ctrl+Alt+Print Screen**. The app minimizes before capture and restores afterward. Escape or right-click cancels a selection.
3. Scan the QR. The friendly address uses `snip2phone.local:8080`, with name-conflict handling. Select **IP address** if your phone or router cannot resolve `.local` names.
4. The app shows **Image opened on phone** after a remote browser loads the image in a visible tab. Touch and hold the image for browser save/share actions, or use Download image to save the PNG. Sharing stays available until Stop, Quit, idle expiry or the post-open timeout.

Screen mode captures the monitor under the mouse when triggered. **All screens** combines the full monitor layout, including displays with negative coordinates. Rectangle selections can cross displays. **Change hotkey** accepts Ctrl, Alt, Shift and Windows/Super combinations and reports conflicts. Shortcuts are saved under `%LOCALAPPDATA%\Snip2Phone\hotkey.json`.

## Windows tray and startup

Normal launches start in the Windows notification area (system tray). Click the Snip2Phone icon to open its window; right-click for Open, Capture screenshot, Stop sharing or Quit. Windows may place the icon in the hidden-icons overflow. The capture shortcut stays active in the background, and completing a capture opens the window to offer its QR.

Close, minimize and Alt+F4 hide the window to the tray while sharing continues. **Quit Snip2Phone** in the tray menu or the app exits and runs cleanup. If the tray icon cannot be created, the window stays accessible through the taskbar.

**Start with Windows** is unchecked by default. Checking it registers only this app under the current user's Windows sign-in startup entries; unchecking removes that entry. It uses the current EXE location, so keep the EXE in a stable folder. No administrator rights are needed. Windows or organization startup policy may still prevent launch. Launching again reopens an existing tray instance. Use `snip2phone.exe --show` to launch with the window open; `--background` explicitly starts hidden. `--image path` opens the sharing window unless `--background` is supplied.

Tray recovery after Explorer/taskbar recreation retries quietly without bringing the app forward. Initial tray creation failure keeps the app accessible.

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

## Tool2Phone: Windows Snipping Tool to phone

The tray icon is **mint in Snip2Phone mode** and **amber in Tool2Phone mode**. Its tooltip names the mode, and it updates while the main window is hidden. The last selected mode is restored at startup, with separate preferences for installed, portable and debug sessions.

Select **Tool2Phone** in the mode switch at the top of the window. **Snip2Phone** is the default mode. The selected mode is remembered; switching back restores your native capture controls and saved shortcut. Tool2Phone changes the title, instructions, progress and tray capture action to reflect the Windows snipping workflow, and hides the native capture/hotkey controls. Windows keeps its normal shortcut and selection UI. Tool2Phone checks only the shortcut/modifier and Escape key states without registering or hooking keyboard input, and pauses the app’s native capture hotkey while this mode is selected. Win+Shift+S cannot be assigned as a native capture shortcut. Tool2Phone requires both a physical **Win+Shift+S** keypress and a **new image in the clipboard within 30 seconds**. Escape cancels the pending match; unchanged clipboard contents, text and expired attempts do not start a share. This is a timing correlation, not proof of which application supplied the image: another copied image during that window can also match.

The image uses the existing LAN/mDNS server and phone page. A **native Windows toast containing the QR code** is submitted shortly after the share is ready. Windows manages its right-side placement, stacking and banner duration; Do Not Disturb and per-app notification settings apply. The notification expires and is removed after **45 seconds**, when the share stops, or when the app quits. Clicking it opens the main window, which retains the QR, hostname/IP choices, phone-open status and cloud fallback options. Dismissing the toast does not stop sharing. A new matching snip replaces an earlier Tool2Phone share; regular Snip2Phone capture/sharing sessions are left alone.

Both capture modes queue a QR notification when the share is ready. The 45-second lifetime starts at QR readiness, so capture/encoding delays cannot expire it early. **Show QR in Windows notification** resends the current QR; a separate notification status and Windows notification settings button help diagnose delivery.

The toast writes only a temporary QR PNG, never the screenshot. It uses its own session-scoped Start Menu notification shortcut/AUMID and per-user sender/COM activation registration without changing the MSI shortcut or installed app preferences. QR files, transient sender registration/shortcut and the notification history entry are cleaned up on normal shutdown. Windows controls how long a banner remains on screen, up to the app's 45-second expiry.

Tool2Phone reads an image snapshot without changing the clipboard or watching/deleting Snipping Tool's Screenshots folder. PNG and Windows DIB/DIBV5 clipboard images are supported, with bounded decoding. Only one app copy per Windows login session can own the listener. If another copy owns the listener, the panel reports that instead of taking it over.

## Phone to computer

Every local sharing page also has **Send to this computer**: choose/drop/paste images or videos, or send a text note. Use **Receive from phone** in either desktop mode to get a QR without taking a screenshot first. Keep the app running and both devices on the same network.

Default destinations are Windows’ **Screenshots** folder in Tool2Phone mode and **Downloads** in Snip2Phone mode, including Windows folder redirection. Change either destination under **Phone → computer**; each is remembered separately, with a **Use default** option. The mode that started the server determines the destination. The computer shows the last receipt and can reveal the received file.

Images and videos are saved unchanged; text becomes a UTF-8 `.txt` file. Each receives a unique name, so existing files are never overwritten. Received files are retained and are **not** subject to screenshot cleanup. Limits are **512 MB per file**, **1 MB of text**, two simultaneous transfers and ten minutes per request. Partial transfers are discarded; stopping sharing cancels pending uploads. The screenshot timeout waits for active incoming transfers to finish. Receive-only sessions follow the idle-sharing timeout and do not offer cloud fallback.

Incoming writes require the current page’s random session token, reject cross-origin browser requests, and are confined to the computer-configured folder. The page remains available to devices that can reach the LAN server; the token prevents cross-site browser writes and is not a device login. Uploaded content is never executed or served back as a browsable directory.

## Windows installation and self-updates

Tagged stable releases publish a per-user MSI installer and a portable EXE. Release builds check GitHub releases in the background, verifies the download against GitHub’s SHA-256 digest, and applies a finished update when you Quit. Closing to the tray keeps the current version running. **Install and restart** is available after sharing stops. A small version indicator appears in the title bar when an update is available. Click it to read that version’s GitHub release notes inside the app, with a link to the exact release page. Notes stay available with staged updates after restart. The Updates panel also offers manual checks, release notes and an automatic-download checkbox.

MSI installations update through Windows Installer; portable copies use Rust’s `self-replace` to keep their existing location. Debug builds do not make online update checks or apply staged updates, and leave release-build preferences untouched. The release tag supplies the app, EXE and MSI versions. See [release workflow, versioning and updater details](RELEASING.md). Artifacts are currently unsigned; actual two-version upgrade/rollback testing remains required before broad distribution.

## Idle sharing timeout

Sharing ends after **5 minutes without activity** by default, even if nobody opens the screenshot. Change or disable **Sharing timeout → Stop sharing when idle** with the 1, 5, 15 or 60 minute presets. Phone requests and completed transfers restart the timer; uploads finish before expiry. Standby time counts. Expiry stops the LAN server, clears the QR and returns to capture/listening in the selected mode. This is separate from file cleanup, and closing the cloud UI does not revoke a provider link.
