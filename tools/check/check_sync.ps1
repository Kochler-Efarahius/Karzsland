param([switch]$DryRun)
$ErrorActionPreference='Stop'
function Test-ExcludedPath([string]$Path) {
    $Path -match '(^|/)(\.idea|发行产物|target|fonts-private|shots|anim-lab|\.ssh)(/|$)|^data/cards\.zip$|\.(bat|exe|key|pfx|pem)$|(^|/)\.env($|\.)|^docs/07-验收/.*\.(png|jpg|webp|gif)$'
}
function Test-PersonalData([string]$Path) {
    # 只放行官方只读库，防止散落在用户目录以外的数据库、事务文件和状态副本入库。
    if ($Path -ceq 'data/官方导出_official/kards.sqlite') { return $false }
    $Path -match '(^|/)(用户数据_user|backups|logs)(/|$)|(^|/)state\.json($|\.)|\.(db|sqlite3?)(-(wal|shm|journal))?$|\.(bak|log)$'
}
if ($DryRun) {
    foreach ($name in '用户数据_user/user.db','用户数据_user/state.json','用户数据_user/任意文件.txt',
                      'tmp/state.json','tmp/user.db-wal','tmp/user.db-shm','tmp/user.db-journal','tmp/copy.sqlite',
                      'data/cards.zip','发行产物/Setup.exe','data/diy-assets/fonts-private/test.ttf') {
        if (!(Test-ExcludedPath $name) -and !(Test-PersonalData $name)) { throw "漏拦 $name" }
        Write-Output "DryRun BLOCK $name"
    }
}
$paths = git -c core.quotepath=false ls-files --cached
if ($LASTEXITCODE -or !$paths) { throw '无法读取索引' }
foreach ($path in $paths) {
    if (Test-ExcludedPath $path) { throw "禁止上传 $path" }
    if (Test-PersonalData $path) { throw "禁止上传个人数据 $path" }
}
$objects = git ls-files --format='%(objectsize) %(path)'
if ($LASTEXITCODE) { throw '无法核对索引大小' }
foreach ($line in $objects) {
    if ($line -match '^(\d+) ' -and [long]$Matches[1] -gt 50000000) { throw "单文件超过 50 MB $line" }
}
$matchesInIndex = git grep --cached -IlE -e 'BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----|gh[pousr]_[a-zA-Z0-9]{36,}|github_pat_[A-Za-z0-9_]{70,}|AKIA[A-Z0-9]{16}|sk-[A-Za-z0-9_-]{40,}' --
if ($LASTEXITCODE -ne 1) { throw "疑似密钥或扫描异常 $matchesInIndex" }
Write-Output "OK $($paths.Count) files"
