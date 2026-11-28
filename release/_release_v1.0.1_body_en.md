DiskOptimizer 1.0.1 introduces a native **System Cleanup** tab built directly in Rust (`src/cleanup.rs`) alongside automatic Windows administrator elevation (`requireAdministrator`), expanding DiskOptimizer from a pure TRIM and defragmentation utility into an all-in-one Windows storage maintenance tool without external scripts or runtime dependencies.

## Highlights

- **Native System Cleanup Tab (`src/cleanup.rs`)** — Added a third navigation tab (`System Cleanup`) integrated into the Obsidian Charcoal & Emerald Teal workbench UI with asynchronous scanning, per-category selection checkboxes, live progress tracking, and a real-time monospace execution log console.
- **Six Built-in Deep Cleanup Targets**:
  1. **Glary Utilities Bloated Logs** (`%APPDATA%\GlarySoft\Glary Utilities\Log`) — Clears accumulated log files left behind by cleaner runs.
  2. **Rust Cargo Cache** (`%USERPROFILE%\.cargo\git` and `registry`) — Reclaims gigabytes of crate checkout and source caches while strictly preserving `%USERPROFILE%\.cargo\bin`.
  3. **Python Package Cache** (`%LOCALAPPDATA%\pip\cache` and `%LOCALAPPDATA%\uv`) — Removes cached wheels and package archives.
  4. **General / AI Cache** (`%USERPROFILE%\.cache`) — Clears cached model weights and tool caches such as `torch`, `huggingface`, and `puppeteer`.
  5. **Orphaned Windows Installers** (`C:\Windows\Installer\*.msi` / `*.msp`) — Cross-references active `LocalPackage` paths directly from the 64-bit Windows Registry (`HKLM\...\Installer\UserData\S-1-5-18\Products` and `Patches`) in ~0.1 seconds via `RegOpenKeyExW` / `RegEnumKeyExW` / `RegQueryValueExW` (`KEY_WOW64_64KEY`). Registered active packages are 100% protected while orphaned legacy installers are safely removed.
  6. **Windows WinSxS Component Store** (`C:\Windows\WinSxS`) — Runs `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` silently (`CREATE_NO_WINDOW`) on a background thread and streams completion percentages to the UI log.
- **Automatic Administrator Elevation (`build.rs`)** — Embedded a `requireAdministrator` application manifest so `Optimize-Volume`, orphaned installer removal under `C:\Windows\Installer`, and DISM component cleanup work immediately upon launch.
- **Automatic Capacity Refresh & Persistent Settings** — Drive free/used capacity bars refresh automatically in the background once cleanup completes, and all six cleanup toggles are saved in `settings.txt` (`Cleanup_Glary`, `Cleanup_Cargo`, `Cleanup_Python`, `Cleanup_Cache`, `Cleanup_Installer`, `Cleanup_WinSxS`).
- **Six-Language Localization (`src/i18n.rs`)** — Full translations for the System Cleanup tab across English, Japanese (`日本語`), Simplified Chinese (`简体中文`), Traditional Chinese (`繁體中文`), French (`Français`), and Spanish (`Español`).

## Screenshot

### System Cleanup tab — scan, selective cleanup, and live execution log

The System Cleanup tab automatically scans reclaimable space on entry (and on demand via **Scan**), displays per-category file counts and sizes—including the count of protected active Windows Installer packages—and streams file deletions and DISM progress into the execution log console below.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.1/06_systemcleanup.png" width="400" alt="System Cleanup tab" />

## Cleanup Targets & Safety Details

| Target | Location | Protection / Behaviour |
|---|---|---|
| Glary Utilities Logs | `%APPDATA%\GlarySoft\Glary Utilities\Log` | Removes accumulated log files; in-use files are skipped |
| Rust Cargo Cache | `%USERPROFILE%\.cargo\git`, `registry` | `%USERPROFILE%\.cargo\bin` is never touched |
| Python Package Cache | `%LOCALAPPDATA%\pip\cache`, `uv` | Clears cached archives; locked files are skipped |
| General / AI Cache | `%USERPROFILE%\.cache` | Clears `torch`, `huggingface`, and other tool caches |
| Orphaned Windows Installers | `C:\Windows\Installer\*.msi`, `*.msp` | Direct Registry `LocalPackage` check protects all active apps; clears read-only attributes on orphans before removal |
| Windows WinSxS Store | `C:\Windows\WinSxS` | Executes `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` with live `%` streaming |

## `settings.txt` Additions

The following keys are persisted alongside the existing drive and boot-time settings:

```text
Cleanup_Glary=True
Cleanup_Cargo=True
Cleanup_Python=True
Cleanup_Cache=True
Cleanup_Installer=True
Cleanup_WinSxS=True
```

## Installation

1. Download `DiskOptimizer.exe` from this release (or build from source via `build.bat`).
2. Place it in any writable directory; `settings.txt` is created next to the executable.
3. Launch `DiskOptimizer.exe` and accept the UAC administrator prompt.

## Changelog

See [md/changelog.md](https://github.com/ussoewwin/Windows-Disk-Optimizer/blob/main/md/changelog.md) for the full version history.
