# Testing Guide & Latest Results (Phase 5 RC)

## Commands

```powershell
cargo fmt --all -- --check
cargo check --offline --all-targets
cargo check --offline --features gpu --all-targets
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline --all-targets
cargo test --offline --test reliability_integration -- --ignored --nocapture
cargo test --offline --test crash_and_stress_integration -- --ignored --nocapture
cargo build --offline --release
npm --prefix browser-extension run build
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1
```

## Verified Suite Summary (2026-12-24)

| Suite | Count | Result | Notes |
|---|---:|---|---|
| Unit (`src/lib.rs`) | 35 | **PASS** | `security`, `db`, `service`, `scheduler`, `ipc` (+DACL), `native_host`, `video_backend`, `desktop`, `win_native`, `engine` (`206` recovery) |
| Unit (`src/main.rs`) | 9 | **PASS** | `app` state & `motion` easing/idle/reduced-motion |
| HTTP Engine (`tests/engine_integration.rs`) | 14 | **PASS** (2.05 s) | Parallel Range, fallback, redirects, 503/429, dynamic limit, sidecar resume, unique destination |
| Named Pipe IPC (`tests/ipc_integration.rs`) | 1 | **PASS** (0.19 s) | DACL + remote rejection, request-ID replay, 2 s URL dedupe, full HTTP download & SHA-256 |
| Reliability (`tests/reliability_integration.rs`) | 4 | **PASS** (4.92 s) | **100 MiB** parallel, 10x simultaneous, ignored-`Range` `200 OK`, cancel cleanup |
| Reliability `#[ignore]` (`1 GiB`) | 1 | **PASS** (45.97 s) | **1 GiB** (1,073,741,824 B) 8-segment streaming SHA-256 |
| Crash & Stress (`tests/crash_and_stress_integration.rs`) | 4 | **PASS** (0.77 s) | Crash recovery, orphan sidecar, **25x simultaneous**, **50 queued + 250 history** SQLite |
| Crash & Stress `#[ignore]` (`>4 GiB`) | 1 | **PASS** (155.71 s) | **4,300,000,000 B (>4 GiB)** 8-segment streaming SHA-256 |
| Optional GPU Build | Check | **PASS** | `cargo check --offline --features gpu --all-targets` |
| Live Local Media E2E | 1 | **PASS** | `ffmpeg` MP4 → local HTTP → `yt-dlp` → `ffprobe` → SHA-256 (`31,121` B, `2.000 s`) |
| Live Native Host Fallback | 1 | **PASS** | `aurex-native-host.exe` stdio `ping` returns clean `ok: false` when desktop closed |
| MV3 Extension (`browser-extension`) | `tsc` | **PASS** | Loaded cleanly in isolated Chrome `159.0.8154.113` profile |
| Installer (`dist/AUREX-Setup.exe`) | E2E | **PASS** | Compiled with **0 warnings** (5.25 s); clean install → launch → upgrade install → launch → uninstall verified |
