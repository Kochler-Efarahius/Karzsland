# 手动上传工具（需求方双击用；add + commit + push 到 GitHub，决策 #107）
# 用法：双击根目录 上传卡兹大陆.bat
#       或 powershell -NoProfile -ExecutionPolicy Bypass -File tools\git\manual_push.ps1 [-Message "提交信息"]
param([string]$Message = '')

try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }   # 输出统一 UTF-8（bat 已 chcp 65001）

# git 解析：先 PATH；没有则读本机路径表 local/machine.json 的 paths.git（键目见 local/machine.md，不入库）
$git = (Get-Command git -ErrorAction SilentlyContinue).Source
if (-not $git) {
    $machineJson = Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'local/machine.json'
    if (Test-Path $machineJson) {
        try { $registered = (Get-Content -LiteralPath $machineJson -Raw -Encoding UTF8 | ConvertFrom-Json).paths.git } catch { }
        if ($registered -and (Test-Path -LiteralPath $registered -PathType Leaf)) { $git = $registered }
    }
}
if (-not $git) {
    Write-Output '[错误] git 不在 PATH，且 local/machine.json 没有可用的 paths.git；把 git 加入 PATH，或在 local/machine.json 的 paths.git 登记。'
    exit 1
}

$repo = & $git -C (Split-Path -Parent $PSCommandPath) rev-parse --show-toplevel   # 脚本可位于 tools/ 任意子夹，git 自行定位仓库根
Set-Location $repo

$status = & $git status --porcelain
if ($status) {
    Write-Output '=== 待提交变更（git status --short）==='
    & $git status --short
    Write-Output ''

    if ([string]::IsNullOrWhiteSpace($Message)) {
        $Message = Read-Host '输入提交信息（直接回车 = 使用默认信息）'
        if ([string]::IsNullOrWhiteSpace($Message)) {
            $Message = "chore: 手动存档 $(Get-Date -Format 'yyyy-MM-dd')"
        }
    }

    & $git add -A
    if ($LASTEXITCODE -ne 0) { throw '无法暂存文件。' }
    & pwsh -NoProfile -File (Join-Path $PSScriptRoot '../check/check_sync.ps1')
    if ($LASTEXITCODE -ne 0) { throw '上传检查未通过。' }
    & $git commit -m $Message
    if ($LASTEXITCODE -ne 0) {
        Write-Output '[错误] 提交失败，检查上方输出（未推送）。'
        exit 1
    }
} else {
    Write-Output '工作区干净，没有要提交的内容（继续补推未推送的本地提交）。'
}

# 上传：推送到 GitHub；失败时提交仍在本地，修复网络/SSH 后再双击即补推（决策 #107）
# 经 cmd 合流 stderr——PS 5.1 直接 2>&1 会把 git 的 stderr 进度行包装成 NativeCommandError 红字块
Write-Output ''
Write-Output '=== 推送到 GitHub（origin/main）==='
$pushOut = cmd /c "`"$git`" push origin main 2>&1" | Out-String
Write-Output $pushOut.TrimEnd()
if ($LASTEXITCODE -ne 0) {
    Write-Output '[错误] 推送失败（提交已保存在本地）：检查网络 / GitHub SSH 认证，修复后再双击即可补推。'
    exit 1
}

Write-Output ''
Write-Output '=== 已上传 GitHub，最近提交 ==='
& $git log --oneline -3
& $git status -sb
