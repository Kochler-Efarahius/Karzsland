# 创建桌面快捷方式「卡兹大陆」→ 根目录 启动卡兹大陆.bat
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File 脚本_scripts\工作流_workflow\创建桌面快捷方式_create-shortcut.ps1
$repo = git -C (Split-Path -Parent $PSCommandPath) rev-parse --show-toplevel   # 脚本位于 脚本_scripts/ 任意子夹，git 自行定位仓库根
$bat  = Join-Path $repo '启动卡兹大陆.bat'
if (-not (Test-Path $bat)) { Write-Error "找不到启动器: $bat"; exit 1 }

$desk = [Environment]::GetFolderPath('Desktop')
$ws   = New-Object -ComObject WScript.Shell
$s    = $ws.CreateShortcut((Join-Path $desk '卡兹大陆.lnk'))
$s.TargetPath       = $bat
$s.WorkingDirectory = $repo
$s.Description      = 'Karzsland 卡兹大陆 — KARDS 本地工作台'
$s.Save()
Write-Output "OK: $(Join-Path $desk '卡兹大陆.lnk')"
