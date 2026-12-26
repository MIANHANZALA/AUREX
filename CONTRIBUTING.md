# Contributing to AUREX

Thank you for contributing to AUREX!

## Local Checks
Before opening a pull request, ensure:
```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Guidelines
- Keep the desktop application 100% Rust-native (Iced GUI; no WebView/Electron/Tauri).
- Preserve the approved AUREX branding and Obsidian Precision Instrument design language.
- Never disable TLS verification or bypass URL/path sanitization.
- Add unit or integration tests for new backend behavior.
