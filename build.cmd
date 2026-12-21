@echo off
setlocal
cd /d "%~dp0"
if not exist out mkdir out
cargo test --locked || exit /b 1
cargo build --locked --release || exit /b 1
copy /y target\release\pulse.exe out\Pulse.exe >nul || exit /b 1
