<#
.SYNOPSIS
    一键同步本地仓库到 GitHub（Kochler-Efarahius/Karzsland）。

.DESCRIPTION
    双击本地库根目录的「上传到GitHub.bat」（本地脚本，不入库）即可调用本脚本。
    推送前先过四道闸门：禁用路径 / 个人 DIY 导出 / 单文件体积 / 密钥扫描。
    闸门同时覆盖「工作区改动」与「已提交但尚未推送的提交」。
    任何一道不过就中止，不提交、不推送。

    日志：07_开发\logs\sync.log

.PARAMETER DryRun
    只做检查，不提交、不推送、不改动暂存区（完全只读）。

.PARAMETER Message
    自定义提交信息；不给则自动生成「auto: 同步 YYYY-MM-DD HH:mm（N 文件）」。

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File "07_开发\tools\sync_github.ps1" -DryRun
#>
[CmdletBinding()]
param(
    [switch]$DryRun,
    [string]$Message = ""
)

try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }
$env:GIT_TERMINAL_PROMPT = '0'   # 缺凭据时立刻失败，不卡在交互提示
$ErrorActionPreference = 'Continue'

function Log([string]$text, [string]$level = 'INFO') {
    $stamp = Get-Date -Format 'yyyy-MM-dd HH:mm:ss'
    $line = "[$stamp][$level] $text"
    Write-Host $line
    try { Add-Content -LiteralPath $script:LogFile -Value $line -Encoding UTF8 } catch { }
}

# ---------------------------------------------------------------- 0. 定位仓库
$root = (& git -C $PSScriptRoot rev-parse --show-toplevel 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($root)) {
    Write-Host "[FAIL] 这个脚本必须放在 git 仓库里运行：$PSScriptRoot" -ForegroundColor Red
    exit 2
}
$root = $root.Trim()
Set-Location -LiteralPath $root

$logDir = Join-Path $root '07_开发\logs'
if (-not (Test-Path -LiteralPath $logDir)) { New-Item -ItemType Directory -Path $logDir -Force | Out-Null }
$script:LogFile = Join-Path $logDir 'sync.log'

Write-Host ""
Write-Host "===== 同步到 GitHub =====" -ForegroundColor Cyan
Write-Host "仓库：$root"
if ($DryRun) { Write-Host "模式：试运行（只检查，不提交不推送）" -ForegroundColor Yellow }
Log "开始（DryRun=$DryRun）"

# ---------------------------------------------------------------- 1. 远程配置
$remote = (& git remote get-url origin 2>$null)
if ($LASTEXITCODE -ne 0 -or [string]::IsNullOrWhiteSpace($remote)) {
    Log "未配置 origin。请先执行：git remote add origin git@github.com:Kochler-Efarahius/Karzsland.git" 'FAIL'
    exit 2
}
$remote = $remote.Trim()
Log "远程 origin = $remote"
if ($remote -notmatch '(?i)github\.com[:/]Kochler-Efarahius/Karzsland(\.git)?$') {
    Log "origin 指向的不是 Karzsland：$remote；已中止，避免推错仓库。" 'FAIL'
    exit 2
}

$branch = (& git rev-parse --abbrev-ref HEAD).Trim()
if ($branch -ne 'main') {
    Log "当前分支是 $branch，不是 main；已中止。" 'FAIL'
    exit 2
}

# ---------------------------------------------------------------- 2. 收集改动（只读，不 add）
$porcelain = @(& git status --porcelain=v1 -uall)
$changed = @()   # 所有改动路径（含删除），用于判断要不要提交
$payload = @()   # 磁盘上仍存在的改动路径（新增/修改），用于闸门检查
foreach ($line in $porcelain) {
    if ($line.Length -lt 4) { continue }
    $flag = $line.Substring(0, 2)
    $p = $line.Substring(3)
    if ($p -match ' -> ') { $p = ($p -split ' -> ')[-1] }
    if ($p.StartsWith('"') -and $p.EndsWith('"')) { $p = $p.Trim('"') }
    $changed += $p
    if ($flag -notmatch 'D' -and (Test-Path -LiteralPath $p -PathType Leaf)) { $payload += $p }
}

# 2b. 未推送提交：工作区已看不到的内容也必须一起过闸门
$upRef = (& git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>$null)
$hasUpstream = ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($upRef))
$ahead = 0
$pendingPaths = @()
$pendingDiff = ""
if ($hasUpstream) {
    $ahead = [int](& git rev-list --count '@{u}..HEAD' 2>$null)
    if ($ahead -gt 0) {
        $pendingPaths = @(& git diff --name-only --diff-filter=ACMR '@{u}..HEAD' 2>$null)
        $pendingDiff = (& git diff -U0 '@{u}..HEAD' -- . 2>$null | Out-String)
    }
} else {
    # 首次推送：全库已跟踪文件都过一遍闸门
    $pendingPaths = @(& git ls-files)
}
$scanPaths = @($payload + $pendingPaths | Sort-Object -Unique)

if ($changed.Count -eq 0) {
    if (-not $hasUpstream) {
        Log "没有新改动，但仓库从未推送过（无上游），直接推送"
    } elseif ($ahead -gt 0) {
        Log "没有新改动，但有 $ahead 个提交未推送，继续推送"
    } else {
        Log "没有需要同步的改动，结束"
        Write-Host "[完成] 已是最新，无需上传。" -ForegroundColor Green
        exit 0
    }
} else {
    Log "待同步路径 $($changed.Count) 个（其中新增/修改 $($payload.Count) 个）"
}
if ($ahead -gt 0) { Log "待推送提交 $ahead 个（一并过闸门）" }

# ---------------------------------------------------------------- 3. 闸门
function Fail-Guard([string]$reason) {
    Write-Host ""
    Write-Host "[拦截] $reason" -ForegroundColor Red
    Log "拦截：$reason" 'FAIL'
    Write-Host "已中止，没有提交、没有推送。请处理后重跑。" -ForegroundColor Yellow
    exit 3
}

# 3.1 禁用路径（个人数据 / 归档 / 缓存）
$forbidden = @(
    '05_KARDS 工作台/data/',
    '06_归档/',
    '04_导出/thumbs/',
    '05_KARDS 工作台/design/app-shots/',
    '05_KARDS 工作台/design/theme-shots/',
    '.obsidian/plugins/'
)
$bad = @($scanPaths | Where-Object {
    $p = $_.Replace('\', '/')
    $hit = $false
    foreach ($f in $forbidden) { if ($p.StartsWith($f)) { $hit = $true; break } }
    $hit
})
if ($bad.Count -gt 0) { Fail-Guard ("出现个人数据/归档路径：" + ($bad -join '、')) }

# 3.2 个人 DIY / 卡组导出
$personal = @($scanPaths | Where-Object { $_ -match '(?i)^04_导出/cards_diy\.jsonl$' -or $_ -match '(?i)^00_AI速读/cards\.diy(\.text)?\.jsonl$' })
if ($personal.Count -gt 0) { Fail-Guard ("出现个人 DIY 导出：" + ($personal -join '、')) }

# 3.3 体积闸门：单文件 50 MB（GitHub 硬限 100 MB，超了历史里就永远带着）
$tooBig = @()
foreach ($f in $scanPaths) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { continue }
    $mb = (Get-Item -LiteralPath $f).Length / 1MB
    if ($mb -gt 50) { $tooBig += ("{0} ({1:N1} MB)" -f $f, $mb) }
}
if ($tooBig.Count -gt 0) { Fail-Guard ("单文件超过 50 MB：" + ($tooBig -join '、')) }

# 3.4 密钥扫描（未推送提交看新增行；待推送/新文件按扩展名逐个扫全文）
$secretRe = 'gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_\-]{35}|-----BEGIN [A-Z ]*PRIVATE KEY-----|sk-[A-Za-z0-9]{32,}|xox[baprs]-[A-Za-z0-9-]{10,}|eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}'
$textExt = @('.md', '.json', '.jsonl', '.py', '.ps1', '.bat', '.cmd', '.js', '.mjs', '.css',
             '.html', '.htm', '.txt', '.yml', '.yaml', '.csv', '.toml', '.ini', '.cfg', '.sql')
$addedLines = (($pendingDiff -split "`n") | Where-Object { $_.StartsWith('+') -and -not $_.StartsWith('+++') }) -join "`n"
$scanText = $addedLines
foreach ($f in $scanPaths) {
    if (-not (Test-Path -LiteralPath $f -PathType Leaf)) { continue }
    $name = [System.IO.Path]::GetFileName($f)
    $ext = [System.IO.Path]::GetExtension($f).ToLower()
    $isEnv = ($name -eq '.env' -or $name -like '.env.*')
    if (-not $isEnv -and $textExt -notcontains $ext -and $name -notin @('.gitignore', '.gitattributes')) { continue }
    if ((Get-Item -LiteralPath $f).Length -gt 8MB) { continue }
    $scanText += "`n" + (Get-Content -LiteralPath $f -Raw -ErrorAction SilentlyContinue)
}
$hit = [regex]::Matches($scanText, $secretRe)
if ($hit.Count -gt 0) { Fail-Guard ("疑似密钥/私钥 " + $hit.Count + " 处（详情不打印，避免二次泄露）") }

Log "闸门全部通过（路径 / 个人数据 / 体积 / 密钥）"

if ($DryRun) {
    Write-Host ""
    $scope = if ($hasUpstream) { "未推送提交 $ahead 个" } else { "首次推送：全库扫描" }
    Write-Host "试运行结果：工作区改动 $($changed.Count) 个路径（新增/修改 $($payload.Count)）；$scope" -ForegroundColor Yellow
    $changed | Select-Object -First 30 | ForEach-Object { Write-Host "    $_" }
    if ($changed.Count -gt 30) { Write-Host "    …… 其余 $($changed.Count - 30) 个" }
    Log "试运行结束（未提交、未推送、未改暂存区）"
    Write-Host "[完成] 试运行通过，本次未提交、未推送。" -ForegroundColor Green
    exit 0
}

# ---------------------------------------------------------------- 4. 暂存 + 提交
& git add -A
if ($LASTEXITCODE -ne 0) { Log "git add 失败" 'FAIL'; exit 4 }

$stagedCount = @(& git diff --cached --name-only).Count
if ($stagedCount -gt 0) {
    if ([string]::IsNullOrWhiteSpace($Message)) {
        $Message = "auto: 同步 {0}（{1} 个文件）" -f (Get-Date -Format 'yyyy-MM-dd HH:mm'), $stagedCount
    }
    & git commit -q -m $Message
    if ($LASTEXITCODE -ne 0) { Log "提交失败（退出码 $LASTEXITCODE）" 'FAIL'; exit 4 }
    Log "已提交：$Message"
}

# ---------------------------------------------------------------- 5. 先拉后推
if ($hasUpstream) {
    Log "拉取远程更新（rebase）…"
    $pullOut = (& git pull --rebase --autostash 2>&1 | Out-String)
    if ($LASTEXITCODE -ne 0) {
        & git rebase --abort 2>$null | Out-Null
        Log "拉取/rebase 失败，已回滚本地 rebase。输出：`n$pullOut" 'FAIL'
        Write-Host "[失败] 与远程有冲突，请手动处理后重试。" -ForegroundColor Red
        exit 5
    }
} else {
    Log "仓库尚无上游分支，按首次推送处理"
}

# ---------------------------------------------------------------- 6. 推送
Write-Host ""
Write-Host "正在推送…（首次较慢；之后只传改动）" -ForegroundColor Cyan
# GitHub 的 443 端口在本机链路上会间歇性被重置，失败就退避重试，别让用户手动点第二次
$pushOut = ""
$pushOk = $false
for ($attempt = 1; $attempt -le 5; $attempt++) {
    $pushOut = (& git push -u origin main 2>&1 | Out-String)
    if ($LASTEXITCODE -eq 0) { $pushOk = $true; break }
    if ($pushOut -match 'Permission denied \(publickey\)|rejected|non-fast-forward') { break }
    if ($attempt -lt 5) {
        Write-Host ("  第 {0} 次失败（{1}），{2} 秒后重试…" -f $attempt, ($pushOut -split "`n")[0].Trim(), (5 * $attempt)) -ForegroundColor Yellow
        Log ("推送第 $attempt 次失败，退避重试：" + ($pushOut -split "`n")[0].Trim()) 'WARN'
        Start-Sleep -Seconds (5 * $attempt)
    }
}
if (-not $pushOk) {
    Log "推送失败：`n$pushOut" 'FAIL'
    Write-Host ""
    if ($pushOut -match 'Permission denied \(publickey\)') {
        Write-Host "原因：SSH 公钥未在 GitHub 上登记，或本机没有密钥。" -ForegroundColor Red
        Write-Host "处理：ssh-keygen -t ed25519 -C `"你的邮箱`"，再把 id_ed25519.pub 贴到 GitHub → Settings → SSH and GPG keys" -ForegroundColor Yellow
    } elseif ($pushOut -match 'Could not resolve|Connection|timed out|unable to access') {
        Write-Host "原因：连不上 GitHub。本机直连 github.com:443 不通，请确认 ~/.ssh/config 里有 ssh.github.com:443 的 Host 配置。" -ForegroundColor Red
    } elseif ($pushOut -match 'rejected|non-fast-forward') {
        Write-Host "原因：远程有你本地没有的提交，先执行 git pull --rebase origin main" -ForegroundColor Red
    } else {
        Write-Host "详见 07_开发\logs\sync.log" -ForegroundColor Red
    }
    exit 5
}

Log "推送成功"
Write-Host ""
Write-Host "[完成] 已上传到 https://github.com/Kochler-Efarahius/Karzsland" -ForegroundColor Green
exit 0
