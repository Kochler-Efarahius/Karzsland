param([switch]$DryRun, [switch]$ReportNewRules)
$ErrorActionPreference='Stop'
# CP936 控制台会把 git 的 UTF-8 输出按 ANSI 解码，导致中文放行字面量失配、中文路径失真（误拦官方数据库文件）。
# 统一输出编码为 UTF-8；CI / 无控制台环境设置失败不中断（按原编码继续）。
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

# 本机附加规则：仓库根 local/machine.json（不入库；CI 克隆上没有这个文件 → 跳过加载）。
# 结构 = { "deny_patterns": [正则字符串…], "paths": {...} }；deny_patterns 命中任一模式即拦截。
# 键目与用途见 local/machine.md（同样不入库）。
$script:RepoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$DenyPatterns = @()
$machineFile = Join-Path $script:RepoRoot 'local/machine.json'
if (Test-Path $machineFile) {
    try {
        $machine = Get-Content -LiteralPath $machineFile -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($machine.deny_patterns) { $DenyPatterns = @($machine.deny_patterns) }
    } catch { throw "local/machine.json 解析失败：$_" }
}
if (-not $DenyPatterns) { $DenyPatterns = @() }

function Test-ExcludedPath([string]$Path) {
    $Path -match '(^|/)(\.idea|local|archive|target|fonts-private|shots|anim-lab|\.ssh)(/|$)|^data/cards\.zip$|\.(bat|exe|key|pfx|pem)$|(^|/)\.env($|\.)'
}
function Test-PersonalData([string]$Path) {
    # 只放行官方只读库，防止散落在用户目录以外的数据库、事务文件和状态副本入库。
    if ($Path -ceq 'data/官方导出_official/kards.sqlite') { return $false }
    $Path -match '(^|/)(用户数据_user|backups|logs)(/|$)|(^|/)state\.json($|\.)|\.(db|sqlite3?)(-(wal|shm|journal))?$|\.(bak|log)$'
}

# ---- 新增通用规则（预编译正则；只作用于入库路径与入库文本文件内容，二进制跳过）----
$script:MediaRx = [regex]::new('(?i)\.(mp4|mov|webm|avi|mkv|mp3|wav|flac|m4a)$')   # 音视频扩展名（对路径）
$script:DriveRx = [regex]::new('(?<![A-Za-z])[A-Za-z]:[\\/]{1,2}[^\s"''<>|*?)]')   # 盘符绝对路径（对内容）；盘符前不能是字母——http(s) 协议头冒号前是字母，不会被当成盘符
$script:BinaryRx = [regex]::new('(?i)\.(png|jpe?g|gif|bmp|webp|ico|icns|tiff?|zip|7z|gz|bz2|xz|zst|tar|rar|ttf|otf|woff2?|eot|pdf|exe|dll|lib|so|dylib|bin|obj|class|jar|wasm|sqlite3?|db|pdb|psd|ai|mp4|mov|webm|avi|mkv|mp3|wav|flac|m4a|ogg|opus|flv|wmv)$')
$script:DenyRx = @($DenyPatterns | ForEach-Object { [regex]::new($_) })   # 无效正则在此直接抛错
$script:UserRx = $null   # 本机用户名（整词、大小写不敏感）；CI 上环境变量为空则跳过该规则
$userNames = @()
if ($env:USERNAME) { $userNames += $env:USERNAME }
if ($env:USERPROFILE) { $userNames += (Split-Path -Leaf $env:USERPROFILE) }
$userNames = @($userNames | Where-Object { $_ } | Select-Object -Unique)
if ($userNames.Count -gt 0) {
    $script:UserRx = [regex]::new('(?i)(?<![A-Za-z0-9_])(?:' + (($userNames | ForEach-Object { [regex]::Escape($_) }) -join '|') + ')(?![A-Za-z0-9_])')
}

function Find-ContentHits([string]$Line, [switch]$SkipPathRules) {
    # 单行内容命中的新规则名列表：盘符路径 / 用户名 / 本机附加规则
    # -SkipPathRules：只读内容豁免生效时跳过盘符/用户名两条「内容夹带路径」规则（本机附加规则仍生效）
    $hits = @()
    if (-not $SkipPathRules) {
        if ($script:DriveRx.IsMatch($Line)) { $hits += '盘符路径' }
        if ($script:UserRx -and $script:UserRx.IsMatch($Line)) { $hits += '用户名' }
    }
    foreach ($rx in $script:DenyRx) { if ($rx.IsMatch($Line)) { $hits += '本机附加规则'; break } }
    return $hits
}
# 只读内容豁免（批 2 第三步之二）：这些是逐字保真的内容数据/历史记录，里面夹带的本机路径改写即失真。
# 豁免只作用于内容类「盘符路径 / 用户名」两规则；路径本身的拦截（个人数据、音视频、密钥等）不受影响。
$script:ContentExempt = @(
    @('data/', '官方只读数据（INDEX.md 与脚本除外）：导出文件与素材原文一字不改'),
    @('docs/reference/cards-md/', '卡牌知识库 md：卡牌内容逐字保真'),
    @('docs/decisions/', 'ADR 正文：决定/理由/放弃方案/原文逐字保真，历史记下的本机路径留给主会话裁夺')
)
function Test-ContentExempt([string]$RelPath) {
    if ($RelPath -eq 'data/INDEX.md') { return $false }                         # 索引可改
    if ($RelPath -match '^data/.+\.(py|ps1|cmd|bat|sh)$') { return $false }     # data/ 下的脚本不豁免
    foreach ($e in $script:ContentExempt) { if ($RelPath.StartsWith($e[0])) { return $true } }
    return $false
}
function Get-ContentHits([string]$RelPath) {
    # 整个文件的命中列表（Rule + Line）；二进制（按扩展名或含 NUL 字节）跳过
    if ($script:BinaryRx.IsMatch($RelPath)) { return @() }
    $exempt = Test-ContentExempt $RelPath
    $full = Join-Path $script:RepoRoot ($RelPath -replace '/', '\')
    $bytes = [System.IO.File]::ReadAllBytes($full)
    if ([Array]::IndexOf($bytes, [byte]0) -ge 0) { return @() }
    $lines = [System.Text.Encoding]::UTF8.GetString($bytes) -split "\r?\n"
    $hits = @()
    for ($i = 0; $i -lt $lines.Count; $i++) {
        foreach ($rule in (Find-ContentHits $lines[$i] -SkipPathRules:$exempt)) {
            $hits += [pscustomobject]@{ Rule = $rule; Line = $i + 1 }
        }
    }
    return $hits
}

if ($DryRun) {
    # 自测：全部样例必须被拦截，任何漏拦即抛错（不读真实索引）
    $n = 0
    foreach ($name in '用户数据_user/user.db','用户数据_user/state.json','用户数据_user/任意文件.txt',
                      'tmp/state.json','tmp/user.db-wal','tmp/user.db-shm','tmp/user.db-journal','tmp/copy.sqlite',
                      'data/cards.zip','local/dist/Setup.exe','data/diy-assets/fonts-private/test.ttf') {
        if (!(Test-ExcludedPath $name) -and !(Test-PersonalData $name)) { throw "漏拦 $name" }
        Write-Output "DryRun BLOCK $name"
        $n++
    }
    # 盘符样例拆开拼装——源码行内不出现字面盘符路径，避免门禁扫到自己命中
    if (!(Find-ContentHits ('旧库备份在 ' + 'D' + ':\backup\notes.md')) -contains '盘符路径') { throw '漏拦 盘符路径样例' }
    Write-Output 'DryRun BLOCK 盘符路径内容样例'
    $n++
    if (Find-ContentHits '见 http://example.com/a 与 https://example.com/b') { throw '误拦 URL：盘符路径规则把协议头的字母冒号当成了盘符' }
    Write-Output 'DryRun PASS URL 不被盘符规则命中'
    $n++
    if (!$script:MediaRx.IsMatch('docs/demo.mp4')) { throw '漏拦 音视频路径样例' }
    Write-Output 'DryRun BLOCK 音视频路径样例'
    $n++
    $script:DenyRx = @([regex]::new('DRYRUNSECRET'))   # 临时样例模式，不依赖真实 machine.json
    if (!(Find-ContentHits 'DRYRUNSECRET=enabled') -contains '本机附加规则') { throw '漏拦 本机附加规则样例' }
    Write-Output 'DryRun BLOCK 本机附加规则样例'
    $n++
    Write-Output "OK $n files"   # DryRun 只跑自测不读索引，N = 拦截样例数
    exit 0
}

$paths = @($(git -c core.quotepath=false ls-files --cached))
if ($LASTEXITCODE -or !$paths) { throw '无法读取索引' }

if ($ReportNewRules) {
    # 存量清零辅助：只报告新规则（盘符路径/用户名/音视频/本机附加规则）命中清单（文件:行号 + 规则名），
    # 不打印命中行内容；不抛异常，退出码 0
    $all = @()
    foreach ($path in $paths) {
        if ($script:MediaRx.IsMatch($path)) {
            $all += [pscustomobject]@{ Rule = '音视频'; Path = $path; Line = 0 }
            continue
        }
        foreach ($h in (Get-ContentHits $path)) {
            $all += [pscustomobject]@{ Rule = $h.Rule; Path = $path; Line = $h.Line }
        }
    }
    foreach ($h in $all) {
        $loc = if ($h.Line -gt 0) { '{0}:{1}' -f $h.Path, $h.Line } else { $h.Path }
        Write-Output ('报告 {0} {1}' -f $h.Rule, $loc)
    }
    $all | Group-Object Rule | ForEach-Object {
        $nf = @($_.Group.Path | Select-Object -Unique).Count
        Write-Output ('统计 {0}: {1} 处 / {2} 文件' -f $_.Name, $_.Count, $nf)
    }
    Write-Output "OK $($paths.Count) files"
    exit 0
}

foreach ($path in $paths) {
    if (Test-ExcludedPath $path) { throw "禁止上传 $path" }
    if (Test-PersonalData $path) { throw "禁止上传个人数据 $path" }
    if ($script:MediaRx.IsMatch($path)) { throw "音视频命中 $path" }
}
$objects = git ls-files --format='%(objectsize) %(path)'
if ($LASTEXITCODE) { throw '无法核对索引大小' }
foreach ($line in $objects) {
    if ($line -match '^(\d+) ' -and [long]$Matches[1] -gt 50000000) { throw "单文件超过 50 MB $line" }
}
$matchesInIndex = git grep --cached -IlE -e 'BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----|gh[pousr]_[a-zA-Z0-9]{36,}|github_pat_[A-Za-z0-9_]{70,}|AKIA[A-Z0-9]{16}|sk-[A-Za-z0-9_-]{40,}' --
if ($LASTEXITCODE -ne 1) { throw "疑似密钥或扫描异常 $matchesInIndex" }
foreach ($path in $paths) {
    foreach ($h in (Get-ContentHits $path)) {   # 内容新规则：盘符路径 / 用户名 / 本机附加规则
        throw ('{0}命中 {1}:{2}' -f $h.Rule, $path, $h.Line)
    }
}
Write-Output "OK $($paths.Count) files"
