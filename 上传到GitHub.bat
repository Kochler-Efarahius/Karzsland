@echo off
rem ============================================================
rem  Double-click to sync this repository to GitHub.
rem  All logic lives in 07_*\tools\sync_github.ps1  (guards + log)
rem  Log: 07_??????\logs\sync.log
rem ============================================================
chcp 65001 >nul
setlocal
cd /d "%~dp0"

powershell -NoProfile -ExecutionPolicy Bypass -Command "$s = (Resolve-Path '07_*\tools\sync_github.ps1' -ErrorAction Stop).Path; & $s"
set "RC=%ERRORLEVEL%"

echo.
if "%RC%"=="0" (
  echo [DONE] Sync finished.
) else (
  echo [FAILED] Exit code %RC% - see 07_??????\logs\sync.log
)
echo.
pause
exit /b %RC%
