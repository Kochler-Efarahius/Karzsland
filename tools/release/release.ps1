# 发行打包入口：PowerShell 5.1 与 7 均可运行。
# 5.1 兼容点：相对路径用自写 Get-RelativePathUnder（.NET Framework 4.8 无 [IO.Path]::GetRelativePath）；
# 写文件仅两处 Set-Content，均显式 -Encoding ascii，不依赖任何版本的默认编码。
#requires -Version 5.1
param([switch]$NoOpen, [string]$Compiler, [string]$ChineseIsl, [switch]$PrintConfig)
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }   # 调原生程序读其输出须先设 UTF-8：双击入口在 CP936 控制台下，cargo metadata 的 UTF-8 输出会被按 ANSI 解码，JSON 被吃字符（坑 #126）
# 5.1 不保证默认加载 ZipFile 所在程序集（7 默认加载），缺失时补挂。
if (-not ('System.IO.Compression.ZipFile' -as [type])) { Add-Type -AssemblyName System.IO.Compression.FileSystem }
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location $root
try {
    # 本机配置：仓库根 local/machine.json（不入库；CI 克隆上没有 → 跳过加载）。键目见 local/machine.md。
    $script:MachinePaths = $null
    $machineFile = Join-Path $root 'local/machine.json'
    if (Test-Path -LiteralPath $machineFile) {
        try { $script:MachinePaths = (Get-Content -LiteralPath $machineFile -Raw -Encoding UTF8 | ConvertFrom-Json).paths }
        catch { throw "local/machine.json 解析失败：$_" }
    }
    # 三级取值：命令行参数 → 环境变量（KZ_*）→ local/machine.json 的 paths.<键>；全缺即报错并提示登记键名。
    # 与 tools/data/subset_fonts.py、tools/data/webp_containerize.py、tools/git/manual_push.ps1 同一口径。
    function Resolve-ConfigPath([string]$Cli, [string]$EnvName, [string]$Key, [string]$Desc) {
        if ($Cli) { return [pscustomobject]@{ Value = $Cli; Source = '命令行参数' } }
        $envVal = [Environment]::GetEnvironmentVariable($EnvName)
        if ($envVal) { return [pscustomobject]@{ Value = $envVal; Source = "环境变量 $EnvName" } }
        if ($script:MachinePaths -and $script:MachinePaths.$Key) {
            return [pscustomobject]@{ Value = [string]$script:MachinePaths.$Key; Source = "machine.json paths.$Key" }
        }
        throw "[fail] $Desc 未配置：传对应参数、设环境变量 $EnvName，或在 local/machine.json 的 paths.$Key 登记（键目见 local/machine.md）。"
    }
    $compilerRes = Resolve-ConfigPath $Compiler 'KZ_INNO_COMPILER' 'inno_compiler' 'Inno Setup 6 编译器 ISCC.exe 位置'
    if (!(Test-Path -LiteralPath $compilerRes.Value -PathType Leaf)) { throw "ISCC.exe 不存在：$($compilerRes.Value)（来源：$($compilerRes.Source)）" }
    $Compiler = (Resolve-Path -LiteralPath $compilerRes.Value).Path
    $langRes = Resolve-ConfigPath $ChineseIsl 'KZ_INNO_CHINESE_ISL' 'inno_chinese_isl' 'Inno Setup 中文语言包 ChineseSimplified.isl 位置'
    if (!(Test-Path -LiteralPath $langRes.Value -PathType Leaf)) { throw "ChineseSimplified.isl 不存在：$($langRes.Value)（来源：$($langRes.Source)）" }
    $lang = (Resolve-Path -LiteralPath $langRes.Value).Path
    if ($PrintConfig) {
        # 只解析并打印两项配置与来源，不构建不打包（自检用）。
        Write-Output "compiler        = $Compiler"
        Write-Output "compiler.src    = $($compilerRes.Source)"
        Write-Output "chinese_isl     = $lang"
        Write-Output "chinese_isl.src = $($langRes.Source)"
        Write-Output 'OK PrintConfig（仅解析配置，未构建）'
        return
    }
    if (!(Get-Command cargo -ErrorAction Ignore)) { throw '未找到 Rust 构建工具。' }
    if ([IO.DriveInfo]::new([IO.Path]::GetPathRoot($root)).AvailableFreeSpace -lt 2GB) { throw '构建盘可用空间不足 2 GiB。' }
    $meta = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    $version = ($meta.packages | Where-Object name -eq 'kz-app').version
    if ($LASTEXITCODE -or $version -notmatch '^\d+\.\d+\.\d+$') { throw '无法读取正式项目版本。' }

    $files = [ordered]@{}
    function Add-Resource([string]$Source, [string]$Dest = $Source) {
        $f = Get-Item -LiteralPath $Source -ErrorAction Ignore
        if (!$f -or !$f.Length -or ($f.LinkType -and !($Dest -eq 'Karzsland.exe' -and $f.LinkType -eq 'HardLink'))) { throw "资源缺失、为空或为链接 $Source" }
        $files.Add($Dest, $f.FullName)
    }
    # .NET Framework 4.8（5.1 运行时）没有 [IO.Path]::GetRelativePath：自写等价实现。
    # 语义按本脚本用例（目标必在基准目录内）：返回以 '\' 分隔的相对路径，不在基准内则抛错。
    function Get-RelativePathUnder([string]$Base, [string]$Path) {
        $baseFull = [IO.Path]::GetFullPath($Base)
        if (!$baseFull.EndsWith('\')) { $baseFull += '\' }
        $pathFull = [IO.Path]::GetFullPath($Path)
        if (!$pathFull.StartsWith($baseFull, [StringComparison]::OrdinalIgnoreCase)) { throw "路径不在基准目录内 $Path" }
        $pathFull.Substring($baseFull.Length)
    }
    foreach ($name in 'cards.csv','cards.jsonl','relations.jsonl','metadata.json','kards.sqlite') { Add-Resource "data/official/$name" }
    foreach ($name in 'counts.json','hqs.json') { Add-Resource "data/ai-index/$name" }
    Add-Resource 'data/cards.zip'
    $cards = [IO.Compression.ZipFile]::OpenRead($files['data/cards.zip'])
    try {
        if ($cards.Entries.Count -ne 1763 -or !$cards.GetEntry('_kz_cards_v1')) { throw '卡图容器不完整。' }
        foreach ($entry in $cards.Entries) {
            if ($entry.FullName -eq '_kz_cards_v1') { continue }
            if ($entry.FullName -notmatch '^[^:\\]+\.jpg$' -or $entry.FullName -match '^/|\.\./' -or !$entry.Length) { throw "卡图容器异常条目 $($entry.FullName)" }
        }
    } finally { $cards.Dispose() }
    foreach ($name in 'Roboto-Black.ttf','SiYuanHeiTi-Normal.otf','SourceHanSansCN-Bold.otf') { Add-Resource "data/diy-assets/fonts/$name" }
    Add-Resource 'data/diy-assets/placeholder.jpg'
    foreach ($name in 'SourceHanSansSC-Regular.subset.ttf','SourceHanSansSC-Medium.subset.ttf','LICENSE-SourceHanSans-OFL.txt') {
        Add-Resource "crates/kz-app/assets/fonts/$name" "assets/fonts/$name"
    }
    foreach ($name in 'analysis','board','cards','decks','diy','settings') {
        Add-Resource "crates/kz-app/assets/home-shots/$name.png" "assets/home-shots/$name.png"
    }
    # 只收项目跟踪的两组位图，拒绝本机额外文件。
    $images = git -c core.quotepath=false ls-files -- data/diy-assets/CardMake crates/kz-app/assets/nations
    if ($LASTEXITCODE) { throw '无法读取受控素材清单。' }
    $images = @($images | Where-Object { $_ -match '\.(png|avif)$' })
    if ($images.Count -ne 198) { throw '素材清单发生变化，请先核对 165 张 DIY 素材及 33 张国家图标。' }
    foreach ($path in $images) { Add-Resource $path ($path -replace '^crates/kz-app/','') }
    Add-Resource 'LICENSE'
    Add-Resource 'crates/kz-app/assets/legal/copyright.md' '版权声明.md'
    cargo build --locked -p kz-app --release -j 2
    if ($LASTEXITCODE) { throw 'Release 构建失败。' }
    Add-Resource (Join-Path $meta.target_directory 'release/karzsland.exe') 'Karzsland.exe'
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($files['Karzsland.exe']).ProductVersion -ne $version) { throw 'EXE 版本不一致。' }

    $id = "v$version-$(Get-Date -Format yyyyMMdd-HHmmss)-$([guid]::NewGuid().ToString('N').Substring(0,6))"
    $stage = Join-Path $root "target/$id/stage"
    $out = Join-Path $root "target/$id/output"
    $final = Join-Path $root "local/dist/$id"
    $null = New-Item -ItemType Directory -Path $out
    foreach ($item in $files.GetEnumerator()) {
        $dest = Join-Path $stage $item.Key
        $null = [IO.Directory]::CreateDirectory((Split-Path $dest))
        [IO.File]::Copy($item.Value,$dest)
    }
    function Test-Payload {
        $actual = Get-ChildItem $stage -Recurse -File -Force
        if ($actual.Count -ne $files.Count) { throw '发行目录中混入额外文件。' }
        foreach ($item in $actual) {
            $name = (Get-RelativePathUnder $stage $item.FullName).Replace('\','/')
            if (!$files.Contains($name) -or $item.LinkType -or
                (Get-FileHash -LiteralPath $item.FullName).Hash -ne (Get-FileHash -LiteralPath $files[$name]).Hash) {
                throw "发行目录内文件异常 $name"
            }
        }
    }
    Test-Payload
    $bytes = (Get-ChildItem $stage -File -Recurse | Measure-Object Length -Sum).Sum + 32MB
    & $Compiler /Qp "/DSourceRoot=$root" "/DStage=$stage" "/DVersion=$version" "/DDest=$out" "/DChinese=$lang" "/DRequiredBytes=$bytes" "$PSScriptRoot/karzsland.iss"
    if ($LASTEXITCODE) { throw 'Inno Setup 编译失败。' }
    $setup = Join-Path $out "Karzsland-v$version-Setup.exe"
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($setup).ProductVersion.Trim() -notin $version,"$version.0") { throw '安装包版本不一致。' }
    Test-Payload
    $flag = Join-Path $stage 'portable.flag'
    Set-Content -LiteralPath $flag -Value $version -Encoding ascii
    $files.Add('portable.flag',$flag)
    $portable = Join-Path $out "Karzsland-v$version-Portable.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage,$portable,[IO.Compression.CompressionLevel]::Fastest,$false,[Text.Encoding]::UTF8)
    $zip = [IO.Compression.ZipFile]::OpenRead($portable)
    try {
        $seen = @{}
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName.Replace('\','/')
            if (!$files.Contains($name) -or $seen.ContainsKey($name)) { throw "便携包混入异常文件 $name" }
            $seen.Add($name,$true)
            $stream = $entry.Open()
            try {
                if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath $files[$name]).Hash) { throw "内容校验失败 $name" }
            } finally { $stream.Dispose() }
        }
        if ($seen.Count -ne $files.Count) { throw '便携包缺件。' }
    } finally { $zip.Dispose() }
    @($setup,$portable) | ForEach-Object { "$((Get-FileHash -LiteralPath $_).Hash)  $(Split-Path $_ -Leaf)" } |
        Set-Content -LiteralPath (Join-Path $out 'SHA256.txt') -Encoding ascii
    $null = [IO.Directory]::CreateDirectory((Split-Path $final))
    # 杀毒软件可能仍在读取刚生成的安装程序。保留原子发布，短暂占用时重试。
    for ($i=0; ; $i++) {
        try { [IO.Directory]::Move($out,$final); break }
        catch {
            if ($i -ge 15 -or (Test-Path -LiteralPath $final)) { throw }
            Start-Sleep -Seconds 1
        }
    }
    Write-Host "已生成 $final"
    if (!$NoOpen) { Invoke-Item -LiteralPath $final }
} catch {
    Write-Error "生成发行包失败，已保留上次成功产物。$($_.Exception.Message)"
} finally { Pop-Location }
