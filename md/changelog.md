# Changelog

## Version 1.0.0

- **Changed**: **the application has been rebuilt in Rust** - the former C# WPF implementation was replaced by a Rust implementation (`eframe` / `egui`, OpenGL) that ships as a single native executable with no .NET, Python, or external DLL dependencies. Features, window layout, the six-language interface (84 strings per language), and the `settings.txt` format are carried over unchanged: multi-stage TRIM / optimization with the 62 × 15 disk map and per-file detail table, boot-time defrag options with their history table, the drive-card carousel with per-drive action menus, and the settings dialog with runtime language switching. The window is per-monitor v2 DPI aware at 980 × 670 logical pixels, and drive capacity figures are refreshed on a worker thread so the main view returns immediately after finishing or stopping an optimization even when network shares are present.
- See [Release Notes v1.0.0](https://github.com/ussoewwin/Smart-Defrag-clean/releases/tag/v1.0.0) for details.
