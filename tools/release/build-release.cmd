@echo off
pwsh.exe -NoProfile -File "%~dp0release.ps1"
if errorlevel 1 pause
