# Unified probe entry (T13/A4): runs the standard probe set against the live app
# and prints one summary table. ASCII-only on purpose (PS 5.1 + no-BOM).
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File design\run-probes.ps1 [-Port 8787]
#
# Probes hit the REAL user library; each probe cleans up what it creates
# (snapshot diff), but keep daily backups enabled as usual.
param(
  [int]$Port = 8787
)
$ErrorActionPreference = "Continue"
$design = $PSScriptRoot
$root = Split-Path $PSScriptRoot -Parent   # workbench root (backend/, data/)
$base = "http://127.0.0.1:$Port"

function Test-Health([string]$url) {
  try {
    $resp = Invoke-WebRequest -Uri "$url/api/health" -UseBasicParsing -TimeoutSec 2
    return ($resp.StatusCode -eq 200)
  } catch { return $false }
}

$node = (Get-Command node -ErrorAction SilentlyContinue).Source
if (-not $node) { $node = "D:\node\node.exe" }
if (-not (Test-Path $node)) { Write-Host "node not found (PATH or D:\node\node.exe)"; exit 2 }

# Reuse a running server, or start a temporary one (stopped at the end).
$py = "C:\Users\Ktu67\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe"
if (-not (Test-Path $py)) { $py = "python" }
$started = $false
$runtime = Join-Path $root "data\runtime.json"
if (-not (Test-Health $base)) {
  if (Test-Path $runtime) { Remove-Item $runtime -Force -ErrorAction SilentlyContinue }
  $proc = Start-Process -FilePath $py -ArgumentList ('"' + (Join-Path $root "backend\server.py") + '" --port ' + $Port) -PassThru -WindowStyle Hidden
  $ok = $false
  for ($i = 0; $i -lt 100; $i++) { Start-Sleep -Milliseconds 200; if (Test-Health $base) { $ok = $true; break } }
  if (-not $ok) {
    Write-Host "server failed to start"
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
    exit 2
  }
  $started = $true
  Write-Host "temp server started (pid $($proc.Id)); it will be stopped at the end."
} else {
  Write-Host "reusing running server on port $Port."
}

# Expectation per probe:
#   summary         = needs "summary: n/n passed" fully passing
#   summary+console = additionally needs "no console errors"
#   console         = needs exit 0 + "no console errors" (probe has no summary)
#   audit           = needs "problems: none"
$expect = @{
  "acceptance" = "summary";
  "cards"      = "summary";
  "boards2"    = "summary+console";
  "analysis"   = "summary+console";
  "settings"   = "summary+console";
  "diy"        = "summary+console";
  "decks"      = "console";
  "audit"      = "audit";
}
$order = @("acceptance","cards","decks","boards2","analysis","settings","audit","diy")

$results = @()
$failures = 0
foreach ($p in $order) {
  $script = Join-Path $design ("probe-" + $p + ".mjs")
  if (-not (Test-Path $script)) {
    $results += ("{0,-10} MISSING" -f $p); $failures++; continue
  }
  Write-Host ("--- probe-" + $p + " ...")
  $out = & $node $script 2>&1
  $code = $LASTEXITCODE
  $text = @($out | ForEach-Object { $_.ToString() })
  $sum = $text | Where-Object { $_ -like "summary: *" } | Select-Object -Last 1
  $consoleOk = ($text | Where-Object { $_ -like "*no console errors*" }).Count -gt 0
  $failCount = ($text | Where-Object { $_ -like "FAIL *" }).Count
  $verdict = "OK"; $detail = ""
  switch ($expect[$p]) {
    "summary" {
      if (-not $sum) { $verdict = "FAIL"; $detail = "no summary line" }
      else {
        $detail = $sum
        $n = $sum -replace "^summary: ", ""
        $a = [int]($n -split "/")[0]
        $b = [int](($n -split "/")[1] -replace " .*", "")
        if ($a -lt $b) { $verdict = "FAIL" }
      }
    }
    "summary+console" {
      if (-not $sum) { $verdict = "FAIL"; $detail = "no summary line" }
      else {
        $detail = $sum
        $n = $sum -replace "^summary: ", ""
        $a = [int]($n -split "/")[0]
        $b = [int](($n -split "/")[1] -replace " .*", "")
        if ($a -lt $b -or -not $consoleOk) { $verdict = "FAIL" }
      }
    }
    "console" {
      if ($code -ne 0 -or -not $consoleOk) { $verdict = "FAIL"; $detail = "exit=$code consoleOk=$consoleOk" }
    }
    "audit" {
      if (($text | Where-Object { $_ -like "*problems: none*" }).Count -eq 0) { $verdict = "FAIL"; $detail = "problems present" }
    }
  }
  if ($failCount -gt 0 -and $verdict -eq "OK") { $verdict = "FAIL"; $detail = "$failCount FAIL line(s)" }
  if ($verdict -ne "OK") {
    $failures++
    $text | Where-Object { $_ -like "FAIL *" } | Select-Object -First 5 | ForEach-Object { Write-Host ("    | " + $_) }
    $text | Select-Object -Last 4 | ForEach-Object { Write-Host ("    | " + $_) }
  }
  $results += ("{0,-10} {1,-5} {2}" -f $p, $verdict, $detail)
}

Write-Host ""
Write-Host "================ probe summary ================"
$results | ForEach-Object { Write-Host $_ }

if ($started) {
  try {
    $info = Get-Content $runtime -Raw | ConvertFrom-Json
    Stop-Process -Id $info.pid -Force -ErrorAction SilentlyContinue
    Write-Host "temp server stopped."
  } catch { }
}

if ($failures -gt 0) { Write-Host "RESULT: $failures probe(s) failed"; exit 1 }
Write-Host "RESULT: all probes OK"
exit 0
