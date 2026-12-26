# Frequently Asked Questions

**Is AUREX really free and open-source?**
Yes. AUREX is licensed under **GPL-3.0-only** with full source code available on GitHub.

**Does AUREX contain telemetry, ads, or web views?**
No. AUREX is a 100% native Rust desktop application built with Iced. It has zero telemetry, zero ads, and no Electron/WebView runtime.

**Where is my data stored?**
Your download database and settings are stored locally under `%APPDATA%\AUREX\AUREX\data\aurex.db`. The Native Messaging host manifest is stored at `%APPDATA%\AUREX\com.aurex.downloader.json`.

**Why does Windows SmartScreen warn when running the installer?**
The v1.0.0 binaries are not yet code-signed with an EV certificate. Always download from the official GitHub Releases page and verify the checksum in `SHA256SUMS.txt`.

**Does AUREX work on Linux or macOS?**
v1.0.0 targets Windows x64 first. Linux and macOS support are planned on the [roadmap](../ROADMAP.md).
