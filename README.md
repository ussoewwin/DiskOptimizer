<p align="center">
  <img src="logo.png" alt="DiskOptimizer" width="220" height="220" />
</p>

<h1 align="center">DiskOptimizer</h1>

<p align="center">
  <strong>A lightweight, ad-free, open-source Windows storage optimization, SSD TRIM, boot-time defragmentation, system cleanup, disk benchmark, and S.M.A.R.T. health monitoring utility written in Rust.</strong>
</p>

---

## Features

- **Single native executable**: Built with Rust + `eframe` / `egui` (OpenGL). No .NET runtime, Python, or external DLLs. A `requireAdministrator` manifest requests elevation at launch so all operations run with full privileges.
- **All-drive workbench overview**: Horizontal storage list with per-drive capacity bars, `SSD` / `HDD` / `NET` badges, and per-drive action selection (`TRIM`, `Defrag & Optimize`, `Free Space`). Network and virtual mounts are detected automatically and left unchecked by default.
- **Multi-stage TRIM & optimization**:
  - **Stage 1 — Analysis**: Recursive filesystem enumeration and cluster map inspection.
  - **Stage 2 — Extent mapping**: Cluster LCN layout, free-space boundaries, and fragmented extents.
  - **Stage 3 — Native Windows optimization**: `Optimize-Volume -ReTrim -SlabConsolidate` for SSDs and `-Defrag` for HDDs, with a real-time 62 × 15 cluster block map and a per-file detail table.
- **Boot-time optimization options**: Pagefile / hibernation, MFT, system files, registry hives, and specified files, with a history view and a status-aware mascot emblem.
- **Native System Cleanup**: Six built-in targets with asynchronous scanning, per-item checkboxes, a live execution log, and automatic drive-capacity refresh after cleanup. No external scripts are used:
  1. Glary Utilities bloated logs
  2. Rust Cargo caches (`git` / `registry`, `bin` preserved)
  3. Python package caches (`pip\cache` / `uv`)
  4. General / AI caches (`~\.cache`, including `torch` and `huggingface`)
  5. Orphaned Windows Installer packages — active packages are protected by a direct registry `LocalPackage` cross-check
  6. Windows WinSxS component store via `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase`
- **Native Disk Benchmark**: Built-in sequential and random transfer-speed benchmark implemented directly on Win32 unbuffered asynchronous I/O (`FILE_FLAG_NO_BUFFERING`, `FILE_FLAG_OVERLAPPED`, and I/O Completion Ports) with no external benchmark binary. Supports four standard workloads (`SEQ1M Q8T1`, `SEQ1M Q1T1`, `RND4K Q32T1`, `RND4K Q1T1`), selectable pass counts (`1 / 3 / 5`) and test file sizes (`256 MiB / 512 MiB / 1 GiB / 2 GiB`), read-first execution with inter-phase cooldown, steady-state 5-second measurement after warm-up, peak MB/s reporting, and automatic cleanup of the temporary `DiskOptimizerBench.tmp` test file.
- **Native Disk Health (S.M.A.R.T.)**: Pure Rust Win32 storage health monitor supporting PCIe NVMe (`IOCTL_STORAGE_QUERY_PROPERTY` Identify + Health Log Page `0x02` and SetupAPI/CfgMgr32 PCIe link speed & width), SATA/ATA (`IOCTL_ATA_PASS_THROUGH` / `SMART_RCV_DRIVE_DATA`) with vendor-specific SSD life & host read/write decoding (Samsung, Crucial/Micron, WD/SanDisk, Intel/Solidigm, Kingston, Kioxia/Toshiba, and generic Phison/SMI controllers), standard USB SAT (`IOCTL_SCSI_PASS_THROUGH_DIRECT`), and major USB-NVMe bridges (**Realtek RTL9210**, **ASMedia ASM236x**, **JMicron JMS583**). Includes localized S.M.A.R.T. attribute tables across all 6 languages with HEX/DEC toggle, configurable auto-refresh (`OFF / 1m / 5m / 10m`) with native Win32 tray alert balloons for high temperature or degraded health, persistent temperature/health history graphs (`smart_history.csv`), SATA AAM/APM control (`SET FEATURES 0xEF`), and one-click clipboard report export.
- **Six-language interface**: English, Japanese (`日本語`), Simplified Chinese (`简体中文`), Traditional Chinese (`繁體中文`), French (`Français`), Spanish (`Español`), switchable at runtime from Settings.
- **Persistent configuration**: Drive selection, per-drive action, boot-time toggles, cleanup toggles, and language are stored in `settings.txt` next to the executable.

---

## Screenshots

### Disk tab — all-drive workbench

The summary strip shows the selection count, the SSD / HDD / NET mix, and the mascot emblem. Each drive is one row with a media-type badge, name, filesystem, free and total capacity, a usage bar, and an action selector. Network and cloud mounts appear with a sky-blue `NET` badge and are unchecked by default.

<img src="png/01_main.png" width="500" alt="Disk tab" />

### Boot-time optimization

A master toggle, five target checkboxes, and the history table of files handled by previous runs. The mascot emblem is surrounded by an emerald glow ring when the feature is enabled.

<img src="png/03_boot.png" width="500" alt="Boot-time optimization tab" />

### System Cleanup

The reclaimable size and file count for the selected categories are shown at the top. **Scan** refreshes the estimate; **Run Cleanup** deletes the selected targets and streams progress and results into the execution log. The installer row shows how many active packages are protected.

<img src="png/06_systemcleanup.png" width="500" alt="System Cleanup tab" />

### Benchmark

Select the target drive, pass count (`1 / 3 / 5`), and test file size (`256 MiB / 512 MiB / 1 GiB / 2 GiB`), then click **Run All** or click an individual workload row to measure Read and Write throughput in MB/s with a live execution log.

<img src="png/08_benchmark.png" width="500" alt="Benchmark tab" />

### Disk Health (S.M.A.R.T.)

Switch between detected physical drives at the top, inspect health status, temperature, PCIe / SATA transfer mode, firmware, serial number, power-on statistics, and host read/write totals, and review the full localized S.M.A.R.T. attribute table with HEX / DEC toggle and clipboard report export.

<img src="png/09_smart.png" width="500" alt="Disk Health (S.M.A.R.T.) tab" />

### Disk Health (S.M.A.R.T.) — history graphs

Toggle **Graph** in the toolbar to view recorded temperature history (with the warning threshold line and Min / Max / Current readings) and remaining health percentage over time.

<img src="png/10_smart_graph.png" width="500" alt="Disk Health history graphs" />

### Optimization in progress — cluster map

The drive tabs show every drive in the current run, with finished drives marked `OK`. The status line reports the stage and percentage, and the 62 × 15 cluster map repaints as analysis and TRIM advance.

<img src="png/04_progress_map.png" width="500" alt="Optimization progress with cluster map" />

### Optimization in progress — per-file detail

The detail view replaces the map with statistic badges for total clusters, cluster size, fragmented files and extents, MFT / system size, and free clusters, followed by the per-file table.

<img src="png/05_progress_detail.png" width="500" alt="Optimization progress with detail table" />

### Settings

Language selection, applied with **Apply** or **OK**, plus run-at-startup and minimize-to-tray-on-close.

<img src="png/02_settings.png" width="500" alt="Settings dialog" />

---

## Usage

### 1. Optimize drives

The **Disk** tab is the default view. Each attached drive appears as a row.

- Tick the checkbox at the left of a row — or click anywhere on the row body — to include that drive. The summary strip updates to `n / total Selected`.
- The badge shows the media class: `SSD` for local solid-state drives, `HDD` for local hard disks, and `NET` for mapped network shares and cloud / virtual mounts (`AirLiveDrive`, `RaiDrive`, `rclone`, `WinFsp`, `Dokan`, and similar). `NET` drives start unchecked so TRIM or defragmentation is never run on them by accident.
- The bar shows used capacity; amber marks a drive at 90% or more.
- The selector on the right sets the action for that drive: `TRIM`, `Defrag & Optimize`, or `Free Space`.
- When more drives are attached than fit on screen, the arrow buttons at the bottom page through the list.

The main button at the top right follows the selection: it reads `TRIM` when every selected drive is an SSD and `Smart Optimize` otherwise. It is disabled when no drive is selected.

### 2. Follow the progress

Once started, the window switches to the progress screen.

- Drive tabs at the top show the drives in the run, with the active one highlighted and finished ones marked `OK`.
- The status line reports the current stage and percentage.
- **Map** shows the 62 × 15 cluster matrix. **Details** shows the statistic badges and the per-file table. The legend below names each cluster state, and the checkbox beside it switches the map to an accessibility-oriented palette.
- The remaining-time estimate, overall progress bar, and the file currently being processed appear at the bottom, together with **Pause** and **Stop**.
- Pause suspends the run and turns into Resume. Stop aborts it and returns to the disk tab. On completion, the finish line offers More Scan and Done.

### 3. Boot-time optimization

The **Boot Time** tab holds a master toggle with an On / Off state and five targets:

- pagefile and hibernation file
- MFT
- system files
- registry hives
- specified files

The settings link at the right of the card opens the Settings dialog. The history table below lists the files handled by previous runs with their size, fragment count, and result.

These options are stored and displayed only; no boot-execute session is registered with Windows.

### 4. System Cleanup

The **System Cleanup** tab scans reclaimable space on entry and offers six independent targets. All six are enabled by default; clear the checkboxes for any category you want to keep.

| Target | What is removed | Protection |
|---|---|---|
| Glary Utilities logs | Accumulated cleaner logs | Files in use are skipped |
| Rust Cargo cache | `.cargo\git` and `.cargo\registry` | `.cargo\bin` is never touched |
| Python package cache | `pip\cache` and `uv` | Locked files are skipped |
| General / AI cache | `~\.cache`, including `torch` and `huggingface` | Locked files are skipped |
| Orphaned installers | `.msi` / `.msp` under `C:\Windows\Installer` | Active packages are identified through the registry `LocalPackage` values and kept; the protected count is shown on the row |
| WinSxS component store | Component-store compaction | Runs `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` on a background thread |

**Scan** refreshes the sizes and file counts. **Run Cleanup** deletes the selected categories in order and writes every step to the execution log, including DISM progress percentages. When it finishes, the summary reports the number of files removed and the space freed, and drive capacities are refreshed automatically.

### 5. Disk Benchmark

The **Benchmark** tab measures sequential and random Read / Write throughput on any local fixed drive using unbuffered overlapped Win32 I/O (`FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED`) backed by an I/O Completion Port (IOCP).

- **Target Drive** — Choose any detected local fixed drive (`C:`, `D:`, etc.).
- **Passes** — Select `1`, `3`, or `5` measurement passes per workload. The peak (maximum) throughput across passes is displayed in decimal `MB/s` (`10⁶ bytes/s`).
- **Test Size** — Select `256 MiB`, `512 MiB`, `1 GiB`, or `2 GiB`. A temporary file (`DiskOptimizerBench.tmp`) is pre-allocated on the target drive and removed automatically when the run finishes or is stopped.
- **Run All / Single Workload** — Click **Run All** to execute all four workloads, or click any workload row to run that test individually. During a run, the button switches to **Stop** so the benchmark can be aborted at any time.

| Workload | Block Size | Access Pattern | Queue Depth / Threads | What it measures |
|---|---|---|---|---|
| `SEQ1M Q8T1` | 1 MiB | Sequential | Q8, 1 thread | Peak sequential NVMe / SSD / HDD bandwidth |
| `SEQ1M Q1T1` | 1 MiB | Sequential | Q1, 1 thread | Single-queue sequential transfer speed |
| `RND4K Q32T1` | 4 KiB | Random | Q32, 1 thread | High-queue-depth random I/O throughput |
| `RND4K Q1T1` | 4 KiB | Random | Q1, 1 thread | Single-queue random 4K latency-bound throughput |

Each pass runs a 0.5-second warm-up followed by a 5-second steady-state measurement window. When running all tests, all Read workloads complete before Write workloads with a 3-second cooldown in between so write buffering and thermal throttling do not skew read scores.

### 6. Disk Health (S.M.A.R.T.)

The **Disk Health (S.M.A.R.T.)** tab scans attached physical drives asynchronously via native Win32 IOCTLs with no external helper utilities.

- **Drive Switcher Strip** — Lists each detected physical drive with its mapped drive letters (`C:`, `D:`, etc.), health status dot, remaining life percentage, and current temperature.
- **Health & Temperature Summary** — Displays the model name, capacity, `NVMe` / `SSD` / `HDD` badge, color-coded **Health Status** (`Good`, `Caution`, `Bad`) and **Temperature** tiles, plus firmware, serial number, interface, transfer mode (including negotiated and maximum PCIe link speed/width such as `PCIe 4.0 x4 | PCIe 4.0 x4`), standard, rotation rate, power-on count, power-on hours, and total host reads/writes.
- **S.M.A.R.T. Attribute Table** — Shows all NVMe health log attributes (`01`–`1D`, including thermal sensors and warning/critical temperature timers) or ATA S.M.A.R.T. attributes (`Current`, `Worst`, `Threshold`, `Raw Values`) with localized attribute names across all 6 languages.
- **SATA SSD Vendor Decoding** — Automatically identifies major SATA SSD vendors (Samsung, Crucial/Micron, WD/SanDisk, Intel/Solidigm, Kingston, Kioxia/Toshiba, and generic Phison/SMI controllers) to calculate accurate remaining life percentage and total host reads/writes in GB.
- **Auto-Refresh & Tray Alerts** — Cycle the **Auto** button (`OFF`, `1m`, `5m`, `10m`) to monitor drives in the background. When any drive reaches the warning temperature threshold (default `55 °C`) or enters `Caution` / `Bad` health, DiskOptimizer dispatches a native Windows notification-area alert balloon.
- **History Graphs (`smart_history.csv`)** — Every scan and auto-refresh appends a timestamped temperature and health sample (up to 500 points per drive) to `smart_history.csv` next to the executable. Switch between **Attributes** and **Graph** at any time to plot temperature and health trends.
- **SATA AAM / APM Control** — When a selected SATA drive advertises Advanced Power Management (APM) or Automatic Acoustic Management (AAM) support, an **AAM/APM** button appears in the toolbar to adjust or disable power/acoustic levels via ATA `SET FEATURES (0xEF)`.
- **Controls** — Toggle raw values between **DEC** and **HEX**, click **Copy** to copy a formatted plain-text S.M.A.R.T. report to the clipboard, or click **Refresh** to re-scan drives.

| Interface / Bridge | Transport Method |
|---|---|
| PCIe NVMe | `IOCTL_STORAGE_QUERY_PROPERTY` (`NVMeDataTypeIdentify` / `NVMeDataTypeLogPage` `0x02`) + SetupAPI / CfgMgr32 PCIe link query |
| SATA / ATA | `IOCTL_ATA_PASS_THROUGH` / `SMART_RCV_DRIVE_DATA` (IDENTIFY, SMART READ DATA, SMART READ THRESHOLDS) |
| USB-SATA (SAT) | `IOCTL_SCSI_PASS_THROUGH_DIRECT` (`ATA PASS-THROUGH 16`, opcode `0x85`) |
| USB-NVMe Bridges | `IOCTL_SCSI_PASS_THROUGH_DIRECT` pass-through for Realtek RTL9210 (`0xE4`), ASMedia ASM236x (`0xE6`), and JMicron JMS583 (`0xA1`) |
| SAS / SATA RAID (CSMI) | `IOCTL_SCSI_MINIPORT` (`CSMISAS` `CC_CSMI_SAS_GET_PHY_INFO` / `CC_CSMI_SAS_STP_PASSTHRU`) over `\\.\ScsiN:` |
| Intel RST / VMD NVMe | `IOCTL_SCSI_MINIPORT` (`IntelNvm` `NVME_PASS_THROUGH_SRB_IO_CODE`) over `\\.\ScsiN:` |

### 7. Settings

Open the menu with the button in the title bar and choose Settings.

- **Language** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. The whole interface switches as soon as you press **Apply** or **OK**.
- **Run automatically at Windows startup**
- **Minimize to system tray when closed**

**Apply** saves without closing, **OK** saves and closes, **Cancel** discards.

---

## `settings.txt`

Written next to the executable, one `key=value` per line. A representative file:

```text
Language=Japanese
C:_Checked=True
C:_Action=trim
D:_Checked=True
D:_Action=trim
BootTime_Enabled=True
BootTime_Pagefile=True
BootTime_Mft=True
BootTime_System=True
BootTime_Registry=True
BootTime_Specified=False
Cleanup_Glary=True
Cleanup_Cargo=True
Cleanup_Python=True
Cleanup_Cache=True
Cleanup_Installer=True
Cleanup_WinSxS=True
Smart_AutoRefreshMin=0
Smart_WarnTemp=55
```

`Language` accepts `Japanese`, `English`, `ChineseSimp`, `ChineseTrad`, `French`, `Spanish`. The `<letter>:_Checked` and `<letter>:_Action` pairs are repeated for every enumerated drive; `_Action` is `trim`, `defrag`, or `freespace`. Boot-time and cleanup keys hold `True` or `False`. `Smart_AutoRefreshMin` accepts `0` (OFF), `1`, `5`, or `10`, and `Smart_WarnTemp` sets the alert threshold in °C (`45`–`85`, default `55`).

---

## Requirements

- Windows 10 or Windows 11 (x64)
- Rust stable toolchain (`x86_64-pc-windows-msvc`) for building from source
- Administrator privileges at launch (the application requests elevation through its manifest)

## Build

```powershell
git clone https://github.com/ussoewwin/Windows-Disk-Optimizer.git
cd Windows-Disk-Optimizer
cargo build --release
```

The standalone executable is generated at `target\release\DiskOptimizer.exe`, or run `build.bat` to copy it to the repository root.

---

## Changelog

See [md/changelog.md](md/changelog.md) for the full version history and release notes links.

---

## License

MIT License
