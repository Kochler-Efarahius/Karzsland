@echo off
rem Double-click entry: use PowerShell 7 if present, else fall back to Windows PowerShell 5.1.
rem release.ps1 runs on both 5.1 and 7.
where pwsh.exe >nul 2>nul
if %errorlevel%==0 (
  pwsh.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0release.ps1"
) else (
  powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0release.ps1"
)
if errorlevel 1 pause
