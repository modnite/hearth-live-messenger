# Full verification pass: build, unit tests, signed-out parity gate, signed-in
# capture. Prints a compact result table and exits non-zero on failure.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\verify.ps1

param(
  [switch]$SkipCapture
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$reference = Join-Path $root "assets\reference\01_MSBLWindowClass_310x700.png"
$failed = $false

Write-Host "== build =="
& powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "build-local.ps1") | Select-Object -Last 2

Write-Host "== tests =="
$tests = & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "test.ps1") 2>&1
$tests | Select-Object -Last 2
if (($tests -join "`n") -notmatch "Failed:\s+0") { $failed = $true }

if (-not $SkipCapture) {
  Write-Host "== signed-out parity =="
  & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "run-and-capture.ps1") -Label verify | Out-Null
  $ours = Get-ChildItem (Join-Path $root "assets\reference") -Filter "verify_*310x700.png" |
    Sort-Object LastWriteTime | Select-Object -Last 1
  if ($ours) {
    $diff = & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "diff-client.ps1") `
      -Ref $reference -Ours $ours.FullName
    $diff | Select-Object -Last 8
    if (($diff -join "`n") -notmatch "pixels > 8 : 8 ") { $failed = $true }
  }
  else {
    Write-Host "no capture produced"
    $failed = $true
  }

  Write-Host "== signed-in capture =="
  Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 1200
  & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "capture-signed-in.ps1") `
    -Label verify-signedin -AutoSignIn -SettleSeconds 9 | Select-Object -Last 1
}

if ($failed) {
  Write-Host "VERIFY: FAILED"
  exit 1
}

Write-Host "VERIFY: ok"
