# Changelog

All notable changes to AUREX are documented in this file.

## [1.0.0] — 2026-12-26

Official public open-source release under **GPL-3.0-only**.

### Highlights
- **Parallel Segmented Download Engine:** HTTP/HTTPS downloads with Range probing, configurable connections per file (default 8), dynamic segment handling, automatic fallback to single-stream transfers, and automatic retry with exponential backoff and `Retry-After` support.
- **Persistent Pause, Resume & Crash Recovery:** Durable segment checkpoints and validator checks (`ETag`, `Last-Modified`, `Content-Range`) preserve valid downloaded data across restarts and unexpected shutdowns. Incompatible partials are preserved as `.stale-*` rather than silently truncated.
- **Real-World Download Compatibility:**
  - Automatic fallback from `416 Range Not Satisfiable` / `400` / `405` / `501` Range probes to plain `GET`.
  - Preflight header-only timeout (`12s`) with live response handoff so single-use signed URLs and chunked unknown-length streams (such as GitHub `codeload.github.com` ZIP archives) complete without duplicate requests or mid-stream timeouts.
  - Safe manual redirects that permanently strip `Cookie` headers when crossing origins.
  - RFC 5987 `filename*` / `filename` `Content-Disposition` parsing and automatic HTML interstitial rejection.
  - Unknown-length transfers display live downloaded bytes instead of misleading `0.00 GB`.
- **Browser Integration (Chromium MV3):** One-click **Register / Fix Now / Repair / Unregister / Test Connection** for Google Chrome, Microsoft Edge, Brave, and Vivaldi over a user-scoped Windows Named Pipe with current-user DACL ACLs. Self-healing IPC listener, real installed browser version detection, unpacked extension detection, and accurate `Connected` vs `Host Ready` status tracking.
- **Download Management & Automation:** Search, status filter tabs, **Select All / Deselect All**, bulk actions, multi-queue coordinator with priority/concurrency/speed limits, overnight scheduling, optional Windows Sleep/Shutdown actions with confirmation and cancellable countdown, batch URL import, CSV export, and actionable error controls (**Retry**, **Open in Browser**, **Update URL**, **Copy Diagnostics**).
- **Video Downloader:** `yt-dlp` and `FFmpeg` integration with metadata extraction, quality/format selection, audio-only mode, live progress, cancellation, and cleanup.
- **Windows Integration & Performance:** System tray icon (close-to-tray, single-click restore, second-launch activation, `TaskbarCreated` recovery), taskbar progress (`ITaskbarList3`), notifications, selectable `WGPU` / `Tiny-Skia` renderers, demand-driven animations, and Reduced Motion support.
- **Release Privacy & Security:** Permanent release `--remap-path-prefix` + `/PDBALTPATH:%_PDB%`, automated ASCII/UTF-16LE binary privacy scanning, Unicode-safe filename sanitization, and Windows handle-based path confinement.
