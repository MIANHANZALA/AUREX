# Third-Party Notices

AUREX itself is licensed under the **GNU General Public License v3.0 only (`GPL-3.0-only`)**. See [LICENSE](LICENSE).

AUREX does **not** bundle third-party external binaries (`yt-dlp`, `FFmpeg`, `FFprobe`). Users install those optionally from their official upstream sources.

## Direct Rust Dependencies (`Cargo.toml`)

All direct Rust dependencies are distributed under permissive open-source licenses compatible with `GPL-3.0-only`:

| Crate | License |
|---|---|
| `iced` | MIT |
| `image` | MIT OR Apache-2.0 |
| `tokio` | MIT |
| `reqwest` | MIT OR Apache-2.0 |
| `rusqlite` | MIT |
| `serde` / `serde_json` | MIT OR Apache-2.0 |
| `url` | MIT OR Apache-2.0 |
| `sha2` | MIT OR Apache-2.0 |
| `hex` | MIT OR Apache-2.0 |
| `directories` | MIT OR Apache-2.0 |
| `chrono` | MIT OR Apache-2.0 |
| `thiserror` | MIT OR Apache-2.0 |
| `tracing` / `tracing-subscriber` | MIT |
| `futures-util` | MIT OR Apache-2.0 |
| `bytes` | MIT |
| `windows` | MIT OR Apache-2.0 |
| `winres` (build-dep) | MIT |
| `tempfile` (dev-dep) | MIT OR Apache-2.0 |

## Browser Extension Dependencies (`browser-extension/package.json`)

Build-time TypeScript tooling only (`typescript`, `@types/chrome`) under Apache-2.0 / MIT.

For full transitive dependency details, run `cargo metadata --format-version 1` or inspect `Cargo.lock` and `browser-extension/package-lock.json`.
