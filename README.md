# Smart Defrag Clean

A lightweight, standalone Windows disk optimization, SSD TRIM, and boot-time defragmentation
utility. Single native executable, no runtime dependencies.

It began as a C# WPF application and has since been rewritten in Rust; this repository now contains
only the Rust implementation.

See [CHANGELOG.md](md/changelog.md) for the version history.

---

## Features

- **Single native executable**: Rust + `eframe` / `egui` (OpenGL). No .NET, Python, or external
  DLLs required.
- **Multi-stage TRIM & optimization**:
  - **Stage 1 — Analysis**: recursive filesystem enumeration and cluster map inspection.
  - **Stage 2 — Extent mapping**: cluster LCN layout, free-space boundaries, fragmented extents.
  - **Stage 3 — Native TRIM**: `Optimize-Volume -ReTrim -SlabConsolidate` for SSDs, `-Defrag` for
    hard disks, with a sweeping visual cluster block transformation.
  - **Real-time disk map**: 62 × 15 cluster block matrix with Free, Fragmented, MFT/System,
    Optimized, Normal, and Processing states, plus a per-file detail table.
- **Boot-time defrag options**: pagefile / hibernation, MFT, system files, registry hives, and
  specified files, with a history table.
- **Six-language interface**: English, Japanese (`日本語`), Simplified Chinese (`简体中文`),
  Traditional Chinese (`繁體中文`), French (`Français`), Spanish (`Español`). 84 strings per
  language, switchable at runtime from the settings dialog.
- **Persistent configuration**: drive selection, per-drive action, boot-time toggles, and language
  are stored in `settings.txt` next to the executable.

---

## Requirements

- Windows 10 or Windows 11 (x64)
- Rust stable toolchain with the `x86_64-pc-windows-msvc` target (build only)

---

## Build

```cmd
build.bat
```

or:

```cmd
cargo build --release
```

`build.bat` runs `cargo build --release` and copies the result to the repository root.
The executable is produced at `target\release\SmartDefragClean.exe`.

---

## Repository layout

| Path | Contents |
|---|---|
| `src/main.rs` | Application state, layout, painting, and input handling |
| `src/i18n.rs` | Compile-time string tables for the six languages |
| `src/win.rs` | Win32 drive enumeration, capacity queries, file enumeration |
| `src/settings.rs` | `settings.txt` read/write |
| `build.rs` | Embeds `app.ico` as the PE icon resource |
| `build.bat` | Release build helper |
| `app.ico`, `app.png` | Application icon and artwork |

---

## `settings.txt`

Written next to the executable, `key=value` per line. A representative file:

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

`Language` accepts `Japanese`, `English`, `ChineseSimp`, `ChineseTrad`, `French`, `Spanish`.
The `<letter>:_Checked` and `<letter>:_Action` pairs are repeated for every enumerated drive
(`_Action` is `trim`, `defrag`, or `freespace`). Boot-time keys hold `True` or `False`.

---

## Technical notes

| Aspect | Implementation |
|---|---|
| GUI | `eframe` / `egui` 0.37, OpenGL, custom-drawn widgets |
| DPI | Per-monitor v2 aware; the layout is authored at 980 × 670 logical pixels |
| Optimization | Windows `Optimize-Volume` cmdlet (no elevation logic in the app) |
| Disk map | 62 × 15 grid painted with the `egui` painter |
| Capacity refresh | `GetDiskFreeSpaceExW`, executed off the UI thread |
| Localization | Compile-time tables, runtime language switching |

- TRIM and defragmentation are delegated to the built-in `Optimize-Volume` cmdlet; the application
  does not request elevation itself.
- `GetDiskFreeSpaceExW` can block for several seconds on network shares (WebDav, cloud-mapped
  drives). Capacity figures are therefore refreshed on a worker thread so the UI returns
  immediately.
- Boot-time options are stored and displayed; the application does not register a boot-execute
  session with the Windows session manager.

---

## License

MIT License
