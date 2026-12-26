# Release Preparation

Before distributing a Windows release (after explicit maintainer approval):
1. Verify `cargo fmt --all -- --check`, `cargo clippy --offline --all-targets -- -D warnings`, and `cargo test --offline --all-targets`.
2. Build release binaries: `cargo build --offline --release`.
3. Build browser extension: `cd browser-extension && npm run build`.
4. Package `aurex.exe`, `aurex-native-host.exe`, `assets/brand/aurex-icon.ico`, `browser-extension/dist/`, and docs into a portable ZIP archive.
5. Generate SHA-256 checksums for every release artifact.
6. Clearly note whether binaries are unsigned.
