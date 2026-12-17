# 手动上传工具（需求方双击用；add + commit + push 到 GitHub，决策 #107）
# 用法：双击根目录 上传卡兹大陆.bat
#       或 powershell -NoProfile -ExecutionPolicy Bypass -File 脚本_scripts\工作流_workflow\手动上传_manual-push.ps1 [-Message "提交信息"]
param([string]$Message = '')

try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }   # 输出统一 UTF-8（bat 已 chcp 65001）

# git 解析：先 PATH，再工具库固定位置（D:\AI\git junction）
$git = (Get-Command git -ErrorAction SilentlyContinue).Source
if (-not $git -and (Test-Path 'D:\AI\git\cmd\git.exe')) { $git = 'D:\AI\git\cmd\git.exe' }
if (-not $git) {
    Write-Output '[错误] git 不在 PATH，也没有 D:\AI\git\cmd\git.exe；请安装 Git 或修复 PATH。'
    exit 1
}

$repo = & $git -C (Split-Path -Parent $PSCommandPath) rev-parse --show-toplevel   # 脚本可位于 脚本_scripts/ 任意子夹，git 自行定位仓库根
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
    & pwsh -NoProfile -File (Join-Path $PSScriptRoot 'check-sync.ps1')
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
