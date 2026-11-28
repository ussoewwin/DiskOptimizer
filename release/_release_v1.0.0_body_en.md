Smart Defrag Clean 1.0.0 is the first public release: a standalone Windows disk optimization utility with SSD TRIM, NTFS defragmentation, and boot-time defragmentation, packaged as a single native executable.

It began as a C# WPF application and has been rewritten in Rust (`eframe` / `egui`, OpenGL). This release carries over the window layout, the feature set, the six-language interface (84 strings per language), and the `settings.txt` format unchanged.

## Highlights

- **Single native executable** — no .NET, Python, or external DLLs. `SmartDefragClean.exe` is the whole application.
- **Multi-stage TRIM and optimization** — filesystem enumeration, extent and cluster mapping, then native TRIM for SSDs (`Optimize-Volume -ReTrim -SlabConsolidate`) or defragmentation for hard disks (`-Defrag`).
- **Live disk map** — a 62 × 15 cluster block matrix covering Free, Fragmented, MFT/System, Optimized, Normal, and Processing states, with a per-file detail table.
- **Boot-time defrag options** — pagefile and hibernation file, MFT, system files, registry hives, and specified files, with a history table.
- **Six-language interface** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. Switchable at runtime from the settings dialog.
- **Persistent configuration** — drive selection, per-drive action, boot-time toggles, and language are stored in `settings.txt` next to the executable.

## Screenshots

### Disk defrag — drive cards

Each attached drive gets a card with its volume label, filesystem, free and total capacity, and an SSD or HDD indicator ring. Tick the checkbox in the top-left to include a drive in the run.

![Disk defrag tab](https://raw.githubusercontent.com/ussoewwin/Smart-Defrag-clean/v1.0.0/png/01_main.png)

### Optimization in progress — cluster map

The status line reports the current stage and percentage. The cluster map repaints as analysis and TRIM advance, and the legend below it names each block state.

![Optimization progress with cluster map](https://raw.githubusercontent.com/ussoewwin/Smart-Defrag-clean/v1.0.0/png/04_progress_map.png)

### Optimization in progress — per-file detail

The detail view replaces the map with a table of file name, path, size, fragment count, starting LCN, cluster length, and state, followed by the statistic badges.

![Optimization progress with detail table](https://raw.githubusercontent.com/ussoewwin/Smart-Defrag-clean/v1.0.0/png/05_progress_detail.png)

### Boot-time defrag

A master toggle, five target checkboxes, and the history table of the files handled by previous runs.

![Boot-time defrag tab](https://raw.githubusercontent.com/ussoewwin/Smart-Defrag-clean/v1.0.0/png/03_boot.png)

### Settings

Language selection, applied with **Apply** or **OK**, plus start-with-Windows and minimize-to-tray-on-close.

![Settings dialog](https://raw.githubusercontent.com/ussoewwin/Smart-Defrag-clean/v1.0.0/png/02_settings.png)

## Installation

1. Download `SmartDefragClean.exe` from this release, or from the repository root.
2. Place it in any folder you have write access to. `settings.txt` is created next to the executable.
3. Run it. There is no installer and nothing is written outside that folder.

The application does not request elevation itself. TRIM and defragmentation are delegated to the built-in `Optimize-Volume` cmdlet, so start it from an elevated shell if that cmdlet requires it in your environment.

## Usage

### 1. Select the drives to optimize

The disk defrag tab is the default view. Drives are shown three cards at a time; use the arrow buttons at the left and right edges, or the dots below the cards, to page through the list.

Tick the checkbox in the top-left of a card to include that drive. Each card shows the volume label, drive letter, and filesystem, the free and total capacity, and an **SSD** or **HDD** ring in the middle.

### 2. Choose the action for each drive

The button at the bottom of each card opens a three-item menu:

| Item | Action |
|---|---|
| TRIM | SSD TRIM: `Optimize-Volume -ReTrim -SlabConsolidate` |
| Optimize | Hard disk defragmentation: `Optimize-Volume -Defrag` |
| Free space | Free-space consolidation |

The chosen item becomes the card's label, so each card shows at a glance what that drive is set to.

### 3. Start the run

Press the wide start button below the cards. The window switches to the progress screen.

### 4. Follow the progress

The progress screen shows, from top to bottom:

- the drive tabs, with the drive being processed highlighted
- a status line naming the current stage and percentage
- the cluster map, or the detail table (see below)
- the colour legend, and a checkbox that switches the map palette to an accessibility-oriented scheme
- estimated remaining time, an overall progress bar, and the file currently being processed
- pause and stop buttons, and the map / detail view switch at the right

The map view shows the 62 × 15 cluster matrix. The detail view shows the per-file table — file or extent name, path, size, fragment count, starting LCN, cluster length, and state — together with the statistic badges for total clusters, cluster size, fragmented files and extents, MFT and system size, and free clusters.

Pause suspends the run and turns into a resume button. Stop aborts the run and returns to the main view.

### 5. Boot-time defragmentation

The boot-time tab holds a master toggle and five targets:

- page file and hibernation file
- MFT
- system files
- registry hives
- specified files

The settings link at the right of the card opens the related settings. The history table below lists the files handled by previous runs, with their size, fragment count, and result.

These options are stored and displayed only: the application does not register a boot-execute session with the Windows session manager.

### 6. Change the language or startup behaviour

Open the menu with the button in the title bar, then choose settings.

- **Language** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. The whole interface switches as soon as you press **Apply** or **OK**.
- **Start with Windows** — launch automatically at sign-in.
- **Minimize to tray on close** — minimize to the notification area instead of exiting.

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
- No runtime, framework, or redistributable is required

## Notes and limitations

- The map palette checkbox changes the colours of the cluster map only; it does not alter the optimization that runs.
- Boot-time options are persisted and displayed, but no boot-execute session is registered with Windows.
- Capacity figures for network shares, including WebDav and cloud-mapped drives, can take seconds to return. They are fetched on a worker thread, so the window stays responsive and the main view returns immediately after a run finishes or is stopped.

## License

MIT License
