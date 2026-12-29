# Browser Extension Setup (Chromium MV3)

AUREX integrates with Chromium browsers via **Native Messaging** over a user-scoped Windows Named Pipe (with current-user DACL ACLs — no open local HTTP server).

![AUREX Browser Integration](images/08-browser-integration.png)

## Supported Browsers

| Browser | Status |
|---|---|
| **Google Chrome** | Tested & verified (auto-interception, right-click, `Connected` handshake) |
| **Microsoft Edge** | Compatible (same MV3 + Native Messaging registry mechanism) |
| **Brave** | Compatible |
| **Vivaldi** | Compatible |

## 1. Download & Extract the Extension

1. Download **`AUREX-Browser-Extension-1.0.0.zip`** from the [latest release](https://github.com/MIANHANZALA/AUREX/releases/latest).
2. Extract it to a **permanent folder** (for example, `Documents\AUREX-Extension`). Do not delete this folder after loading it.

## 2. Load Unpacked in Your Browser

1. Open your browser's extensions page:
   - Chrome: `chrome://extensions`
   - Edge: `edge://extensions`
   - Brave: `brave://extensions`
   - Vivaldi: `vivaldi://extensions`
2. Enable **Developer mode** (top-right toggle).
3. Click **Load unpacked** and select the folder that **directly** contains `manifest.json` (do not select an outer wrapper folder created by ZIP extraction). Both `AUREX-Browser-Extension-1.0.0.zip` and the repository's `browser-extension/` folder include prebuilt `dist/` files ready for **Load unpacked**.

## 3. Register & Verify in AUREX

You do **not** need to edit JSON files or Windows Registry keys manually.

1. Open **AUREX → Browser Integration**.
2. AUREX automatically detects installed browsers, their real installed versions, and loaded AUREX extensions (read-only profile scan).
3. Click **Register** (or **Fix Now** / **Repair** if a registration needs updating).
   - AUREX writes the canonical manifest at `%APPDATA%\AUREX\com.aurex.downloader.json` pointing to the live `aurex-native-host.exe` while preserving `allowed_origins` for all other browsers.
4. Click **Test Connection** to verify the native host (`Host Ready`).
5. Click the **AUREX** extension icon in your browser toolbar (or start a download) to complete the live handshake (`Connected`).

## Updating the Extension

1. Extract the newer `AUREX-Browser-Extension-*.zip` into the **same** folder, replacing existing files.
2. Open `chrome://extensions` (or your browser's extensions page) and click the **Reload** icon on **AUREX Download Capture**.

## Permissions & Privacy

- **`downloads`:** Intercepts HTTP/HTTPS downloads only when enabled and only cancels the browser download after AUREX verifies and accepts the transfer.
- **`contextMenus`:** Adds **Download with AUREX** to the link context menu.
- **`cookies`:** Reads origin-scoped cookies **in memory only** to hand off authorized downloads; cookies are never written to disk, never logged, and permanently stripped on cross-origin redirects.
- **`nativeMessaging`:** Communicates strictly with `com.aurex.downloader` on the local machine.
- **`storage`:** Stores your extension interception preferences locally.

## Troubleshooting

- **`Manifest file is missing or unreadable`:** The folder selected in **Load unpacked** does not directly contain `manifest.json` (common when ZIP extraction creates an extra nested subfolder). Open the extracted folder and select the inner folder where `manifest.json`, `popup.html`, and `dist/` sit side by side.
- **`Host Ready` instead of `Connected`:** Click the AUREX extension toolbar icon once or start a download to complete the live extension-originated handshake.
- **`Extension Not Installed`:** Confirm **AUREX Download Capture** is loaded and enabled in that specific browser.
- **`Host Registration Error`:** Click **Fix Now** on the browser card.
- **Browser falls back to downloading normally:** That is intentional whenever a URL requires browser-only authentication, returns an HTML login/confirmation page, or AUREX is unreachable.
