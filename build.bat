@echo off
echo Building DedupPrint (release)...
cargo +stable-x86_64-pc-windows-gnu build --release
if %errorlevel% neq 0 (
    echo Build failed!
    pause
    exit /b %errorlevel%
)
echo.
echo Build succeeded: target\release\DedupPrint.exe
pause
