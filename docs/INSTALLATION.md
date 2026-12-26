# Installation Guide

AUREX **1.0.0** targets **Windows 10 / 11 (64-bit)**.

## Option 1: Windows Installer (Recommended)

1. Download **`AUREX-Setup-1.0.0.exe`** from the [latest release](https://github.com/MIANHANZALA/AUREX/releases/latest).
2. Optionally verify its SHA-256 hash against **`SHA256SUMS.txt`**:
   ```powershell
   Get-FileHash .\AUREX-Setup-1.0.0.exe -Algorithm SHA256
   ```
3. Run the installer. It installs per-user into `%LOCALAPPDATA%\Programs\AUREX` (administrator privileges are not required).
4. Launch **AUREX** from the Start Menu or desktop shortcut.

### Windows SmartScreen Note

AUREX 1.0.0 binaries are currently **unsigned** (no commercial EV code-signing certificate yet). Windows SmartScreen may display *"Windows protected your PC"*. If you downloaded the installer from the official GitHub release and verified its SHA-256 checksum, click **More info → Run anyway**.

## Option 2: Portable Package

1. Download **`AUREX-Portable-1.0.0.zip`** from the [latest release](https://github.com/MIANHANZALA/AUREX/releases/latest).
2. Verify its SHA-256 checksum against **`SHA256SUMS.txt`**.
3. Extract the archive to a permanent folder of your choice.
4. Run `aurex.exe`.

Keep `aurex-native-host.exe` in the same folder as `aurex.exe` for browser integration.

## Updating AUREX

- **Installer users:** Download and run the newer `AUREX-Setup-*.exe`. Your download history, settings, partial files, and browser extension `allowed_origins` are automatically preserved.
- **Portable users:** Exit AUREX completely from the system tray (**Exit AUREX**), then replace the executables with the new release.

## Uninstallation

- Open **Windows Settings → Apps → Installed apps → AUREX → Uninstall**.
- Uninstalling removes the application binaries, shortcuts, and Native Messaging registry entries.
- Your downloaded files and database under `%APPDATA%\AUREX\AUREX\data\aurex.db` are preserved unless you remove them manually.
