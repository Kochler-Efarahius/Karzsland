param(
  [int]$Port = 8787,
  [switch]$NoBrowser
)
# ASCII-only on purpose: Windows PowerShell 5.1 mis-parses UTF-8 without BOM.
$ErrorActionPreference = "Stop"
try { $host.UI.RawUI.WindowTitle = "Kards Continent - Local Server" } catch { }
$root = $PSScriptRoot
$py = "C:\Users\Ktu67\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe"
if (-not (Test-Path $py)) { $py = "python" }
$server = Join-Path $root "backend\server.py"
$data = Join-Path $root "data"
New-Item -ItemType Directory -Force -Path $data | Out-Null
$runtime = Join-Path $data "runtime.json"

function Test-Health([string]$url) {
  try {
    $resp = Invoke-WebRequest -Uri "$url/api/health" -UseBasicParsing -TimeoutSec 2
    return ($resp.StatusCode -eq 200)
  } catch { return $false }
}

function Show-App([string]$url) {
  Write-Host "Kards app: $url"
  if ($NoBrowser) { return }
  $edges = @(
    "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    "C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    (Join-Path $env:LOCALAPPDATA "Microsoft\Edge\Application\msedge.exe")
  )
  $edge = $edges | Where-Object { Test-Path $_ } | Select-Object -First 1
  if ($edge) {
    Start-Process $edge -ArgumentList @("--app=$url", "--window-size=1400,900")
  } else {
    Start-Process $url
  }
}

# Reuse an already running instance (single instance).
$base = "http://127.0.0.1:$Port"
if (Test-Health $base) {
  Write-Host "Existing Kards instance detected; reusing it."
  Show-App $base
  exit 0
}

# Startup baseline check (T13/A4): tools/verify.py data layer (--skip-tests, fast).
# Warn only, never block the app from starting.
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false) } catch { }
$devDir = Get-ChildItem (Split-Path $root -Parent) -Directory | Where-Object { $_.Name -like "07_*" } | Select-Object -First 1
if ($devDir) {
  $verify = Join-Path $devDir.FullName "tools\verify.py"
  if (Test-Path $verify) {
    Write-Host "Running baseline check (verify.py --skip-tests) ..."
    $vout = & $py $verify --skip-tests 2>&1
    if ($LASTEXITCODE -eq 0) {
      Write-Host "verify OK:" ($vout | Select-Object -Last 2 | ForEach-Object { $_.ToString() })
    } else {
      Write-Host "VERIFY WARNING: baseline check failed (exit $LASTEXITCODE); starting anyway." -ForegroundColor Yellow
      $vout | Select-Object -Last 8 | ForEach-Object { Write-Host ("  | " + $_.ToString()) }
    }
  }
}

if (Test-Path $runtime) { Remove-Item $runtime -Force -ErrorAction SilentlyContinue }
$proc = Start-Process -FilePath $py -ArgumentList ('"' + $server + '" --port ' + $Port) -PassThru -WindowStyle Hidden

$url = $base
$ready = $false
for ($i = 0; $i -lt 100; $i++) {
  Start-Sleep -Milliseconds 200
  if (Test-Path $runtime) {
    try {
      $info = Get-Content $runtime -Raw | ConvertFrom-Json
      if ($info.pid -eq $proc.Id) {
        $url = "http://127.0.0.1:" + $info.port
        if (Test-Health $url) { $ready = $true; break }
      }
    } catch { }
  }
  if ($proc.HasExited) { break }
}

if (-not $ready -and (Test-Path $runtime)) {
  try {
    $info = Get-Content $runtime -Raw | ConvertFrom-Json
    $url = "http://127.0.0.1:" + $info.port
    if (Test-Health $url) { $ready = $true }
  } catch { }
}

if (-not $ready) {
  $log = Join-Path $data "server.log"
  Write-Host "Failed to start. Log:" $log
  if (Test-Path $log) { Get-Content $log -Tail 20 }
  if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
  exit 1
}

Show-App $url
Write-Host "Press Ctrl+C to stop the local server."
try {
  Wait-Process -Id $proc.Id
} finally {
  if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
}