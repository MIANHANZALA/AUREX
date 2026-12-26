# Troubleshooting

## Closing AUREX keeps it running in the background

That is intentional when **Minimize to tray** is enabled (default). Click the **AUREX** icon in the Windows hidden tray bar (or relaunch AUREX from Start/Desktop) to restore the window. Right-click the tray icon and choose **Exit AUREX** to quit completely.

## Browser downloads are not intercepted

1. Open **AUREX → Browser Integration**.
2. Confirm your browser card shows **Connected** (or **Host Ready**).
3. If it shows **Registration Required** or **Host Registration Error**, click **Register** / **Fix Now**.
4. Ensure **AUREX Download Capture** is loaded and enabled in `chrome://extensions` (or your browser's extensions page).

## A download falls back to Chrome

AUREX intentionally returns the download to Chrome when:
- The server returns `401` / `403` / `407` (browser-only authentication required).
- The server returns an HTML login or confirmation page instead of a file.
- The native host is unreachable or times out.

## Failed download shows `403` or expired URL

Open **Download Details** on the failed item to use **Retry**, **Update URL** (for expired signed links), **Open in Browser**, or **Copy Diagnostics** (redacted).

## High GPU usage or rendering glitches

Switch the rendering engine in **Settings → Appearance → Rendering Engine** between `Automatic`, `Hardware Accelerated (WGPU)`, and `Power Saving (Tiny-Skia)`, then restart AUREX.
