@echo off
chcp 65001 >nul
cd /d "%~dp0"

echo Starting RustOnAna (release build)...
cargo run --release --bin anatomy-app

if errorlevel 1 (
    echo.
    echo Failed to start RustOnAna. Press any key to close...
    pause >nul
)
