<p align="center">
  <img src="logo.png" alt="DiskOptimizer" width="220" height="220" />
</p>

<h1 align="center">DiskOptimizer</h1>

<p align="center">
  <strong>A lightweight, ad-free, open-source Windows storage optimization, SSD TRIM, and boot-time defragmentation utility written in Rust.</strong>
</p>

---

## Features

- **Single native executable**: Built with Rust + `eframe` / `egui` (OpenGL). No external runtime dependencies.
- **Multi-stage TRIM & optimization**:
  - **Stage 1 — Analysis**: Recursive filesystem enumeration and cluster map inspection.
  - **Stage 2 — Extent mapping**: Cluster LCN layout, free-space boundaries, and fragmented extents.
  - **Stage 3 — Native Windows optimization**: `Optimize-Volume -ReTrim -SlabConsolidate` for SSDs and `-Defrag` for HDDs with a real-time 62 × 15 cluster block map and per-file detail table.
- **All-drive workbench overview**: Horizontal storage list with per-drive capacity bars, SSD/HDD badges, and per-drive action selection (`TRIM`, `Defrag & Optimize`, `Free Space`).
- **Boot-time optimization options**: Pagefile / hibernation, MFT, system files, registry hives, and specified files, with a history view.
- **Six-language interface**: English, Japanese (`日本語`), Simplified Chinese (`简体中文`), Traditional Chinese (`繁體中文`), French (`Français`), Spanish (`Español`), switchable at runtime from Settings.
- **Persistent configuration**: Drive selection, per-drive action, boot-time toggles, and language are stored in `settings.txt` next to the executable.

---

## Requirements

- Windows 10 or Windows 11 (x64)
- Rust stable toolchain (`x86_64-pc-windows-msvc`)

## Build

```powershell
git clone https://github.com/ussoewwin/Windows-Disk-Optimizer.git
cd Windows-Disk-Optimizer
cargo build --release
```

The standalone executable is generated at `target\release\DiskOptimizer.exe` (or run `build.bat` to copy it to the repository root).

---

## Changelog

See [md/changelog.md](md/changelog.md) for the full version history and release notes links.

---

## License

MIT License
