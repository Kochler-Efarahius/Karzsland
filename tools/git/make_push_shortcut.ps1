# 创建桌面快捷方式「卡兹大陆-上传」→ 根目录 上传卡兹大陆.bat（决策 #107）
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File tools\git\make_push_shortcut.ps1
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }   # git 输出按 UTF-8 解码，防中文仓库路径乱码（bat 入口另有 chcp 65001 兜底）
$git = (Get-Command git -ErrorAction SilentlyContinue).Source
if (-not $git) {
    # PATH 里没有 git → 读本机路径表 local/machine.json 的 paths.git（键目见 local/machine.md，不入库）
    $machineJson = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'local/machine.json'
    if (Test-Path $machineJson) {
        try { $registered = (Get-Content -LiteralPath $machineJson -Raw -Encoding UTF8 | ConvertFrom-Json).paths.git } catch { }
        if ($registered -and (Test-Path -LiteralPath $registered -PathType Leaf)) { $git = $registered }
    }
}
if (-not $git) { Write-Error 'git 不在 PATH，且 local/machine.json 没有可用的 paths.git；把 git 加入 PATH，或在 local/machine.json 的 paths.git 登记。'; exit 1 }
$repo = & $git -C (Split-Path -Parent $PSCommandPath) rev-parse --show-toplevel   # 脚本位于 tools/ 任意子夹，git 自行定位仓库根
$bat  = Join-Path $repo '上传卡兹大陆.bat'
if (-not (Test-Path $bat)) { Write-Error "找不到上传器: $bat"; exit 1 }

$desk = [Environment]::GetFolderPath('Desktop')
$ws   = New-Object -ComObject WScript.Shell
$s    = $ws.CreateShortcut((Join-Path $desk '卡兹大陆-上传.lnk'))
$s.TargetPath       = $bat
$s.WorkingDirectory = $repo
$s.Description      = 'Karzsland 卡兹大陆 — 上传 GitHub（git add + commit + push）'
$s.Save()
Write-Output "OK: $(Join-Path $desk '卡兹大陆-上传.lnk')"
