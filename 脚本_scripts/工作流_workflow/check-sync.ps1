param([switch]$DryRun)
$ErrorActionPreference='Stop'
function Test-ExcludedPath([string]$Path) {
    $Path -match '(^|/)(用户数据_user|\.idea|发行产物|target|fonts-private|shots|anim-lab|backups|logs|\.ssh)(/|$)|^data/cards\.zip$|\.(bat|db|bak|log|exe|key|pfx|pem)$|(^|/)\.env($|\.)|^docs/07-验收/.*\.(png|jpg|webp|gif)$'
}
if ($DryRun) {
    foreach ($name in '用户数据_user/user.db','用户数据_user/state.json','data/cards.zip','发行产物/Setup.exe') {
        if (!(Test-ExcludedPath $name)) { throw "漏拦 $name" }
        Write-Output "DryRun BLOCK $name"
    }
}
$paths = git -c core.quotepath=false ls-files --cached
if ($LASTEXITCODE -or !$paths) { throw '无法读取索引' }
foreach ($path in $paths) { if (Test-ExcludedPath $path) { throw "禁止上传 $path" } }
$objects = git ls-files --format='%(objectsize) %(path)'
if ($LASTEXITCODE) { throw '无法核对索引大小' }
foreach ($line in $objects) {
    if ($line -match '^(\d+) ' -and [long]$Matches[1] -gt 50000000) { throw "单文件超过 50 MB $line" }
}
$matchesInIndex = git grep --cached -IlE -e 'BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----|gh[pousr]_[a-zA-Z0-9]{36,}|github_pat_[A-Za-z0-9_]{70,}|AKIA[A-Z0-9]{16}|sk-[A-Za-z0-9_-]{40,}' --
if ($LASTEXITCODE -ne 1) { throw "疑似密钥或扫描异常 $matchesInIndex" }
Write-Output "OK $($paths.Count) files"
