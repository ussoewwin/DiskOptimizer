<p align="center">
  <img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.2/07.png" width="600" alt="DiskOptimizer v1.0.2" />
</p>

DiskOptimizer 1.0.2 refines drive classification for cloud and network-mounted volumes and updates the Boot-Time Optimization view to use the original rabbit mascot emblem throughout the interface.

## Highlights

- **Network & Virtual Drive Auto-Detection (`src/win.rs`)** — Enumerates both local fixed drives (`DRIVE_FIXED`) and mapped network shares (`DRIVE_REMOTE`), and automatically classifies any volume whose filesystem is not a standard local Windows filesystem (`NTFS`, `FAT32`, `FAT`, `EXFAT`, `REFS`) as a network/virtual drive. Cloud and virtual mount drivers such as `AirLiveDrive`, `RaiDrive`, `rclone`, `WinFsp`, and `Dokan` are no longer misidentified as SSDs.
- **Unchecked by Default for Network Drives** — Newly detected network and virtual drives default to `checked = false` so they are excluded from accidental TRIM or defragmentation runs unless explicitly selected by the user.
- **`NET` Media Badge & Summary Counter (`src/main.rs`)** — Network drives now display a sky-blue `NET` pill badge instead of `SSD`, and the top summary strip reports `SSD`, `HDD`, and `NET` counts separately when network drives are present.
- **Boot-Time Optimization Mascot Emblem (`src/main.rs`)** — Replaced the legacy monitor-and-gauge graphic in the Boot-Time Optimization tab with the circular rabbit mascot emblem surrounded by a status-aware emerald glow ring.
- **Documentation (`README.md`)** — Updated repository documentation to match the latest build and feature set.

## Technical Details

### Network / Virtual Drive Detection Logic

| Condition | Classification | Default Selection | Badge |
|---|---|---|---|
| `GetDriveTypeW == DRIVE_REMOTE` | Network Drive (`is_network = true`) | Unchecked (`false`) | `NET` |
| `GetDriveTypeW == DRIVE_FIXED` with non-local FS (e.g., `AirLiveDrive-2`, `RaiDrive`, `WinFsp`, `Dokan`) | Network / Virtual Drive (`is_network = true`) | Unchecked (`false`) | `NET` |
| `GetDriveTypeW == DRIVE_FIXED` with local FS (`NTFS`, `FAT32`, `FAT`, `EXFAT`, `REFS`) | Local SSD (`is_ssd = true`) | Checked (`true`) | `SSD` |

> **Note:** Existing entries already saved in `settings.txt` preserve their user-configured `<letter>:_Checked` state.

## Installation

1. Download `DiskOptimizer.exe` from this release (or build from source via `build.bat`).
2. Place it in any writable directory; `settings.txt` is created next to the executable.
3. Launch `DiskOptimizer.exe` and accept the UAC administrator prompt.

## Changelog

See [md/changelog.md](https://github.com/ussoewwin/Windows-Disk-Optimizer/blob/main/md/changelog.md) for the full version history.
