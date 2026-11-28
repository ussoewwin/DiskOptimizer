DiskOptimizer 1.0.0 is a standalone, ad-free, open-source Windows storage optimization utility with SSD TRIM, NTFS defragmentation, and boot-time optimization options, packaged as a single native Rust executable.

## Highlights

- **Single native executable** — built with Rust (`eframe` / `egui`, OpenGL). No .NET, Python, or external DLLs. `DiskOptimizer.exe` is the entire application.
- **Original Workbench UI** — Obsidian Charcoal & Emerald Teal theme, all-drive horizontal storage list with usage progress bars, SSD/HDD pill badges, and per-drive action selectors.
- **Multi-stage TRIM and optimization** — filesystem enumeration, extent and cluster mapping, then native TRIM for SSDs (`Optimize-Volume -ReTrim -SlabConsolidate`) or defragmentation for hard disks (`-Defrag`).
- **Live disk map** — a 62 × 15 cluster block matrix covering Free, Fragmented, MFT/System, Optimized, Normal, and Processing states, with a per-file detail table.
- **Boot-time defrag options** — pagefile and hibernation file, MFT, system files, registry hives, and specified files, with a history table.
- **Six-language interface** — English, Japanese, Simplified Chinese, Traditional Chinese, French, Spanish. Switchable at runtime from Settings.
- **Persistent configuration** — drive selection, per-drive action, boot-time toggles, and language are stored in `settings.txt` next to the executable.

## Installation

1. Download `DiskOptimizer.exe` from this release or build from source.
2. Place it in any writable folder (`settings.txt` is created next to the executable).
3. Run `DiskOptimizer.exe` (use an elevated shell if `Optimize-Volume` requires Administrator privileges on your system).

## License

MIT License
