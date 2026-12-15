@echo off
rem Karzsland upload tool: stage all, ask for a message, commit, push to GitHub.
rem NOTE: keep this file ASCII-only -- cmd.exe parses .bat in ANSI/GBK, not UTF-8.
rem Chinese dir/file names are resolved at runtime via wildcards, never as literals.
cd /d "%~dp0"
set "SCDIR="
set "PS1="
for /d %%d in (*_scripts) do set "SCDIR=%%~fd"
if not defined SCDIR (
  echo scripts dir not found
  pause
  exit /b 1
)
for /r "%SCDIR%" %%f in ("*manual-push*.ps1") do set "PS1=%%~ff"
if not defined PS1 (
  echo push script not found in scripts dir
  pause
  exit /b 1
)
chcp 65001 >nul
powershell -NoProfile -ExecutionPolicy Bypass -File "%PS1%"
echo.
pause
