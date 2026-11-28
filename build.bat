@echo off
cd /d "%~dp0"
echo Building SmartDefragClean (Rust)...
cargo build --release
if %ERRORLEVEL% equ 0 (
    copy /Y "target\release\SmartDefragClean.exe" "SmartDefragClean.exe" >nul
    echo [SUCCESS] SmartDefragClean.exe built and copied.
) else (
    echo [ERROR] Build failed.
)
