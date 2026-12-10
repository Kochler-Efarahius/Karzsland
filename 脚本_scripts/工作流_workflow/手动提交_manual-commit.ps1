# 手动提交工具（需求方手动提交用；只 add + commit，绝不 push）
# 用法：双击根目录 提交卡兹大陆.bat
#       或 powershell -NoProfile -ExecutionPolicy Bypass -File 脚本_scripts\手动提交_manual-commit.ps1 [-Message "提交信息"]
param([string]$Message = '')

try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }   # 输出统一 UTF-8（bat 已 chcp 65001）

if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
    Write-Output '[错误] git 不在 PATH，请先安装 Git 或修复 PATH。'
    exit 1
}
$repo = git -C (Split-Path -Parent $PSCommandPath) rev-parse --show-toplevel   # 脚本可位于 脚本_scripts/ 任意子夹，git 自行定位仓库根
Set-Location $repo

$status = git status --porcelain
if (-not $status) {
    Write-Output '工作区干净，没有要提交的内容。'
    exit 0
}

Write-Output '=== 待提交变更（git status --short）==='
git status --short
Write-Output ''

if ([string]::IsNullOrWhiteSpace($Message)) {
    $Message = Read-Host '输入提交信息（直接回车 = 使用默认信息）'
    if ([string]::IsNullOrWhiteSpace($Message)) {
        $Message = "chore: 手动存档 $(Get-Date -Format 'yyyy-MM-dd')"
    }
}

git add -A
git commit -m $Message
if ($LASTEXITCODE -ne 0) {
    Write-Output '[错误] 提交失败，检查上方输出。'
    exit 1
}

Write-Output ''
Write-Output '=== 提交完成（只提交到本地，未推送）==='
git log -1 --oneline
