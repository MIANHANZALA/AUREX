# Building From Source

## Requirements

- **Windows 10 / 11 (x64)**
- **Rust** `1.88+` (`rustup` stable with `rustfmt` and `clippy`)
- **Node.js** `22+` (for building the Chromium browser extension)
- **Inno Setup 6** (optional, required only to build `AUREX-Setup-1.0.0.exe`)
- **Python 3** (optional, used by `scripts/check-release-privacy.ps1`)

## Build & Verify

```powershell
# 1. Check formatting, lints, and tests (locked dependencies)
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets

# 2. Build the browser extension
cd browser-extension
npm ci
npm run build
cd ..

# 3. Build remapped release binaries
powershell -ExecutionPolicy Bypass -File scripts/build-release.ps1

# 4. Package installer, portable ZIP, extension ZIP, checksums & run privacy gate
powershell -ExecutionPolicy Bypass -File scripts/package-windows.ps1 -Version 1.0.0
```

Release artifacts are written to `dist/`.
