@echo off
cargo build --release
if %errorlevel% neq 0 exit /b %errorlevel%
copy /y target\release\DiskOptimizer.exe DiskOptimizer.exe >nul
echo Built DiskOptimizer.exe successfully.
