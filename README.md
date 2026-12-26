<div align="center">
  <img src="docs/images/banner.png" alt="AUREX — Beyond Downloading." width="100%" />

  <h1>AUREX</h1>
  <p><strong>Beyond Downloading.</strong></p>

  <p>
    AUREX is a modern, free and open-source download manager for Windows, built with Rust.
    It combines parallel downloads, persistent resume, browser integration and advanced download
    management in a clean, native desktop interface.
  </p>

  <p>
    <a href="https://github.com/MIANHANZALA/AUREX/releases/latest">
      <img src="https://img.shields.io/github/v/release/MIANHANZALA/AUREX?style=flat-square&color=0ea5e9&label=Release" alt="Latest Release" />
    </a>
    <a href="https://github.com/MIANHANZALA/AUREX/releases">
      <img src="https://img.shields.io/github/downloads/MIANHANZALA/AUREX/total?style=flat-square&color=0f766e&label=Downloads" alt="Total Downloads" />
    </a>
    <a href="LICENSE">
      <img src="https://img.shields.io/github/license/MIANHANZALA/AUREX?style=flat-square&color=475569&label=License" alt="License" />
    </a>
    <img src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20x64-1e293b?style=flat-square" alt="Windows x64" />
    <a href="https://github.com/MIANHANZALA/AUREX/actions/workflows/ci.yml">
      <img src="https://github.com/MIANHANZALA/AUREX/actions/workflows/ci.yml/badge.svg?style=flat-square" alt="CI Status" />
    </a>
  </p>

  <p>
    <a href="https://github.com/MIANHANZALA/AUREX/releases/latest">
      <img src="https://img.shields.io/badge/Download%20Latest%20Release-v1.0.0-0ea5e9?style=for-the-badge" alt="Download Latest Release" />
    </a>
  </p>
</div>

<p align="center">
  <img src="docs/images/01-dashboard.png" alt="AUREX Dashboard" width="100%" />
</p>

---

## Why AUREX?

Most modern download tools are either closed-source, cluttered with dated interfaces, or wrapped in heavy web runtimes. **AUREX** is engineered in **100% native Rust** using **Iced (`0.14.0`)**, **Tokio**, **reqwest (`rustls-tls`)**, and **SQLite** — delivering crisp visuals, reliable transfer integrity, and transparent privacy with zero telemetry and zero ads.

## Features

- **Parallel Segmented Downloading:** Range probing with configurable connections per file (default 8), dynamic segment coordination, and automatic single-stream fallback when servers do not support byte ranges.
- **Persistent Pause, Resume & Crash Recovery:** Durable segment checkpoints and validator checks (`ETag`, `Last-Modified`, `Content-Range`). Incompatible partial files are preserved as `.stale-*` rather than silently truncated.
- **Automatic Retry & Real-World Compatibility:** Exponential backoff with `Retry-After` support, automatic HTTP `416` fallback to plain `GET`, headers-only preflight timeout with live stream reuse for single-use signed URLs and chunked GitHub `codeload.github.com` ZIP archives, RFC 5987 `filename*` / `filename` `Content-Disposition` parsing, and HTML login-page rejection.
- **Chromium Browser Integration (MV3):** Automatic download interception, right-click **Download with AUREX**, duplicate prevention, safe browser fallback, real installed-version detection, unpacked extension detection, and one-click **Register / Fix Now / Repair / Test Connection**.
- **Download Queues & Scheduling:** Multiple queues with priority ordering, per-queue concurrency and speed caps, overnight schedule windows, and optional Windows Sleep/Shutdown completion actions behind confirmation and a cancellable countdown.
- **Bandwidth Management:** Global, per-queue, and per-download speed limits enforced concurrently at runtime.
- **Video Downloader:** Optional `yt-dlp` and `FFmpeg` integration for authorized non-DRM media with metadata extraction, quality/format selection, audio-only mode, live progress, and cancellation.
- **Download Categories, History & Bulk Management:** Automatic categorization, SQLite WAL persistence, search, filter tabs, **Select All / Deselect All**, bulk Resume/Pause/Remove, batch URL import, and CSV export.
- **Windows Native Integration:** System tray icon (close-to-tray, single-click restore, second-launch activation, `TaskbarCreated` recovery), taskbar progress (`ITaskbarList3`), and native notifications.
- **Rendering & Accessibility:** Selectable `Automatic`, `Hardware Accelerated (WGPU)`, and `Power Saving (Tiny-Skia)` rendering engines, demand-driven animations, and Reduced Motion support.

## Screenshots Gallery

| | |
|---|---|
| ![Downloads](docs/images/02-downloads.png)<br/>**Downloads** | ![Download Details](docs/images/03-download-details.png)<br/>**Download Details** |
| ![Categories](docs/images/04-categories.png)<br/>**Categories** | ![Queue Manager](docs/images/05-queue-manager.png)<br/>**Queue Manager** |
| ![Scheduler](docs/images/06-scheduler.png)<br/>**Scheduler** | ![Video Downloader](docs/images/07-video-downloader.png)<br/>**Video Downloader** |
| ![Browser Integration](docs/images/08-browser-integration.png)<br/>**Browser Integration** | ![Settings](docs/images/09-settings.png)<br/>**Settings** |

## Installation

Download the latest release from **[GitHub Releases](https://github.com/MIANHANZALA/AUREX/releases/latest)**:

- **Windows Installer (recommended):** `AUREX-Setup-1.0.0.exe` (per-user install, no admin required)
- **Portable Archive:** `AUREX-Portable-1.0.0.zip`
- **Browser Extension:** `AUREX-Browser-Extension-1.0.0.zip`
- **Checksums:** `SHA256SUMS.txt`

See the full **[Installation Guide](docs/INSTALLATION.md)** for updating, uninstallation, preserving download history, and Windows SmartScreen guidance for unsigned builds.

## Browser Integration Setup

1. Extract `AUREX-Browser-Extension-1.0.0.zip` to a permanent folder.
2. Open `chrome://extensions` (or `edge://extensions`, `brave://extensions`, `vivaldi://extensions`), enable **Developer mode**, click **Load unpacked**, and select the extracted folder.
3. Open **AUREX → Browser Integration** and click **Register** (or **Fix Now** / **Repair**).
4. Click **Test Connection**, then click the AUREX extension icon in your browser toolbar to complete the live handshake (`Connected`).

See **[Browser Setup Guide](docs/BROWSER_SETUP.md)** for full instructions, browser compatibility, permissions, and troubleshooting.

## Video Downloader Setup

Install `yt-dlp` and `FFmpeg` optionally from their official sources (AUREX does not bundle third-party binaries):

```powershell
winget install --id yt-dlp.yt-dlp --exact
winget install --id Gyan.FFmpeg --exact
```

See **[Video Downloader Guide](docs/VIDEO_DOWNLOADER.md)**.

## System Requirements

- **OS:** Windows 10 or Windows 11 (64-bit)
- **Architecture:** x64
- **Optional:** Chromium-based browser (Chrome, Edge, Brave, or Vivaldi) for extension capture; `yt-dlp` & `FFmpeg` for video downloads

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+N` | Open Quick Download |
| `Ctrl+F` | Focus search bar |
| `Ctrl+1` – `Ctrl+9` | Switch between application screens |
| `Escape` | Close active modal or context menu |

## Build From Source

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
npm --prefix browser-extension ci
npm --prefix browser-extension run build
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -Version 1.0.0
```

See **[Build Guide](docs/BUILD.md)** and **[Architecture Overview](docs/ARCHITECTURE.md)**.

## Privacy & Security

- **Zero Telemetry:** No analytics, tracking, or outbound calls outside user-initiated downloads.
- **Origin-Scoped Cookies:** Handed off in memory only for authorized captures; never logged, never stored on disk, and permanently stripped across cross-origin redirects.
- **Hardened IPC:** User-scoped Windows Named Pipe with restrictive current-user DACL ACLs and self-healing listener recovery.
- **Release Binary Privacy:** Release builds apply `--remap-path-prefix` and `/PDBALTPATH:%_PDB%`, verified by an automated ASCII/UTF-16LE privacy gate (`scripts/check-release-privacy.ps1`).
- **Path Safety:** Unicode-safe filename sanitization and Windows handle-based destination confinement.

Report vulnerabilities privately using **[SECURITY.md](SECURITY.md)**.

## Known Limitations

- **Windows x64 only** in v1.0.0 (Linux and macOS planned on the roadmap).
- **Unsigned binaries** in v1.0.0 (verify SHA-256 against `SHA256SUMS.txt`).
- **Unpacked extension install** required until Chrome Web Store / Edge Add-ons publishing is completed.
- **Browser-only auth / HTML interstitials** intentionally fall back to Chrome so downloads are never lost.

## Documentation

- [Installation Guide](docs/INSTALLATION.md)
- [Browser Extension Setup](docs/BROWSER_SETUP.md)
- [Video Downloader Guide](docs/VIDEO_DOWNLOADER.md)
- [Build From Source](docs/BUILD.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)
- [FAQ](docs/FAQ.md)
- [Roadmap](ROADMAP.md)
- [Changelog](CHANGELOG.md)
- [Third-Party Notices](THIRD_PARTY_NOTICES.md)

## Contributing

Contributions are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) before opening a pull request.

## License

AUREX is licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**. See [LICENSE](LICENSE) for full terms.

## Acknowledgements

Built with [Iced](https://github.com/iced-rs/iced), [Tokio](https://tokio.rs/), [reqwest](https://github.com/seanmonstar/reqwest), [rusqlite](https://github.com/rusqlite/rusqlite), and the Rust ecosystem. Optional video extraction integrates with [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org/).
