# Changelog

## Version 1.0.2

- **Network & Virtual Drive Auto-Detection**: Automatically identifies both Win32 remote drives (`DRIVE_REMOTE`) and cloud/virtual mount filesystems outside standard local Windows filesystems (`NTFS`, `FAT32`, `FAT`, `EXFAT`, `REFS` — such as `AirLiveDrive`, `RaiDrive`, `rclone`, `WinFsp`, `Dokan`) as network drives instead of SSDs, and leaves them unchecked by default.
- **`NET` Badge & Summary Counter**: Added a sky-blue `NET` media-type badge on network drive rows and a `NET` count in the top summary strip alongside `SSD` and `HDD`.
- **Boot-Time Tab Mascot Emblem**: Replaced the legacy monitor-and-gauge graphic in the Boot-Time Optimization tab with the circular rabbit mascot emblem and status-aware emerald glow ring.
- **Documentation**: Updated `README.md` to reflect the latest repository structure and features.
- See [Release Notes v1.0.2](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.2) for details.

## Version 1.0.1

- **Native System Cleanup Tab**: Added a third navigation tab (`System Cleanup`) with an asynchronous Rust cleanup engine (`src/cleanup.rs`), live size scanning, per-item checkboxes persisted to `settings.txt`, real-time execution log console, and automatic drive capacity refresh upon completion.
- **Six Built-in Deep Cleanup Targets**:
  - Glary Utilities bloated logs (`AppData\Roaming\GlarySoft\Glary Utilities\Log`)
  - Rust Cargo caches (`~/.cargo\git` and `registry`, while preserving `bin`)
  - Python package caches (`pip\cache` and `uv`)
  - General / AI caches (`~/.cache`, including `torch` and `huggingface`)
  - Orphaned Windows Installer packages (`C:\Windows\Installer\*.msi` / `*.msp`) via direct 64-bit Win32 Registry `LocalPackage` cross-checking to protect all active installations
  - Windows WinSxS component store compaction via `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` with live progress output
- **Automatic Administrator Elevation**: Embedded a Windows `requireAdministrator` application manifest via `build.rs` so storage optimization, orphaned installer cleanup, and DISM run with full privileges out of the box.
- **Six-Language Localization**: Added full translations for the System Cleanup interface across English, Japanese, Simplified Chinese, Traditional Chinese, French, and Spanish.
- See [Release Notes v1.0.1](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.1) for details.

## Version 1.0.0

- **Initial Release**: Built in Rust (`eframe` / `egui`, OpenGL) as a single standalone native Windows executable (`DiskOptimizer.exe`) with zero external runtime dependencies.
- **Original UI & Theme**: Deep Obsidian Charcoal & Emerald Teal palette, pill-style segmented navigation, all-drive horizontal workbench list with per-drive capacity bars, SSD/HDD badges, and per-drive action menus (`TRIM`, `Defrag & Optimize`, `Free Space`).
- **Multi-stage Optimization & Live Disk Map**: 62 × 15 real-time cluster map, per-file detail table, boot-time optimization options with history table, background capacity refresh, and six-language localization (`English`, `日本語`, `简体中文`, `繁體中文`, `Français`, `Español`).
- See [Release Notes v1.0.0](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.0) for details.
