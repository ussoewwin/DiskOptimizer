DiskOptimizer 1.0.0 is the first public release: a standalone, ad-free, open-source Windows storage optimization utility with SSD TRIM, NTFS defragmentation, and boot-time optimization options, packaged as a single native Rust executable.

## Highlights

- **Single native executable** — built with Rust (`eframe` / `egui`, OpenGL). No .NET, Python, or external DLLs. `DiskOptimizer.exe` is the entire application.
- **Original workbench UI** — Obsidian Charcoal and Emerald Teal palette, pill-style segmented navigation, and a horizontal storage list where every attached drive gets a row with a usage bar, an SSD or HDD pill badge, and its own action selector.
- **Multi-stage TRIM and optimization** — filesystem enumeration, extent and cluster mapping, then native TRIM for SSDs (`Optimize-Volume -ReTrim -SlabConsolidate`) or defragmentation for hard disks (`Optimize-Volume -Defrag`).
- **Live disk map** — a 62 × 15 cluster block matrix covering Free, Fragmented, MFT/System, Optimized, Normal, and Processing states, with a per-file detail table and statistic badges.
- **Boot-time optimization options** — pagefile and hibernation file, MFT, system files, registry hives, and specified files, with a history table.
- **Six-language interface** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. Switchable at runtime from Settings.
- **Persistent configuration** — drive selection, per-drive action, boot-time toggles, and language are stored in `settings.txt` next to the executable.

## Screenshots

### Disk tab — all-drive workbench

Every attached drive is one row: selection checkbox, media-type badge, volume label, drive letter and filesystem, free and total capacity, a usage bar with the used percentage, and a three-item action selector on the right. The summary strip counts the selection and the media mix, and carries the primary button. Arrow buttons page through the list when more drives are attached than fit on one screen.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.0/01_main.png" width="500" alt="Disk tab" />

### Optimization in progress — cluster map

The row of drive tabs shows every drive in the current run, with an `OK` badge once a drive finishes. The status line reports the stage and percentage, and the cluster map repaints as analysis and TRIM advance.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.0/04_progress_map.png" width="500" alt="Optimization progress with cluster map" />

### Optimization in progress — per-file detail

The detail view replaces the map with statistic badges for total clusters, cluster size, fragmented files and extents, MFT and system size, and free clusters, followed by the per-file table: name, path, size, fragment count, starting LCN, cluster length, and state.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.0/05_progress_detail.png" width="500" alt="Optimization progress with detail table" />

### Boot-time optimization

A master toggle, five target checkboxes, and the history table of the files handled by previous runs.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.0/03_boot.png" width="500" alt="Boot-time optimization tab" />

### Settings

Language selection, applied with **Apply** or **OK**, plus run-at-startup and minimize-to-tray-on-close.

<img src="https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/download/v1.0.0/02_settings.png" width="500" alt="Settings dialog" />

## Installation

1. Download `DiskOptimizer.exe` from this release, or build from source.
2. Place it in any folder you have write access to. `settings.txt` is created next to the executable.
3. Run it. There is no installer and nothing is written outside that folder.

The application does not request elevation itself. TRIM and defragmentation are delegated to the built-in `Optimize-Volume` cmdlet, so start it from an elevated shell if that cmdlet requires it in your environment.

## Usage

### 1. Pick the drives

The disk tab is the default view. Each row shows the volume label, drive letter, filesystem, free and total capacity, and a usage bar. Tick the checkbox at the left of a row — or click anywhere on the row body — to include that drive. The summary strip at the top updates to `n / total Selected` and counts the SSD and HDD mix.

If more drives are attached than fit on the screen, the arrow buttons at the bottom page through the list and the counter shows the current page.

### 2. Choose the action for each drive

The button at the right of each row opens a three-item menu:

| Item | Action |
|---|---|
| Trim | SSD TRIM: `Optimize-Volume -ReTrim -SlabConsolidate` |
| Defrag & Optimize | Hard disk defragmentation: `Optimize-Volume -Defrag` |
| Free Space | Free-space consolidation |

The chosen item becomes the row's label, so each row shows at a glance what that drive is set to.

### 3. Start the run

The primary button sits at the right of the summary strip. Its label follows the selection: `Trim` when every selected drive is an SSD, `Smart Optimize` otherwise. It reads `Please select a drive` and is disabled when nothing is selected.

### 4. Follow the progress

The progress screen shows, from top to bottom:

- one tab per drive in the run, with the drive being processed highlighted and finished drives marked `OK`
- a status line naming the current stage and percentage
- the cluster map, or the detail view
- the colour legend, a checkbox that switches the map palette to an accessibility-oriented scheme, and the Map / Details switch at the right
- estimated remaining time, an overall progress bar, and the file currently being processed
- Pause and Stop buttons

The map view shows the 62 × 15 cluster matrix. The detail view shows the five statistic badges and the per-file table.

Pause suspends the run and turns into Resume. Stop aborts it and returns to the disk tab. When the run finishes, a completion line reports the drive and action, and offers More Scan and Done.

### 5. Boot-time optimization

The boot-time tab holds a master toggle with an On / Off state, five targets (page file and hibernation file, MFT, system files, registry hives, specified files), a settings link, and the history table of the files handled by previous runs.

These options are stored and displayed only: the application does not register a boot-execute session with the Windows session manager.

### 6. Change the language or startup behaviour

Open the menu with the button in the title bar, then choose Settings.

- **Language** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. The whole interface switches as soon as you press **Apply** or **OK**.
- **Run automatically at Windows startup**
- **Minimize to system tray when closed**

**Apply** saves without closing, **OK** saves and closes, **Cancel** discards.

## `settings.txt`

Written next to the executable, one `key=value` per line. A representative file:

```
Language=Japanese
C:_Checked=True
C:_Action=trim
D:_Checked=True
D:_Action=trim
BootTime_Enabled=False
BootTime_Pagefile=True
BootTime_Mft=True
BootTime_System=True
BootTime_Registry=True
BootTime_Specified=False
```

`Language` accepts `Japanese`, `English`, `ChineseSimp`, `ChineseTrad`, `French`, `Spanish`. The `<letter>:_Checked` and `<letter>:_Action` pairs are repeated for every enumerated drive (`_Action` is `trim`, `defrag`, or `freespace`). Boot-time keys hold `True` or `False`.

## Requirements

- Windows 10 or Windows 11 (x64)
- Rust stable toolchain with the `x86_64-pc-windows-msvc` target (build only)

## Notes and limitations

- The map palette checkbox changes the colours of the cluster map only; it does not alter the optimization that runs.
- Boot-time options are persisted and displayed, but no boot-execute session is registered with Windows.
- Capacity figures for network shares, including WebDav and cloud-mapped drives, can take seconds to return. They are fetched on a worker thread, so the window stays responsive and the disk tab returns immediately after a run finishes or is stopped.

## License

MIT License
