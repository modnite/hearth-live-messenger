# Build-copy-run-capture loop for the WPF app.
# .NET refuses to run the app straight off the V: SMB share, so the build output
# is copied to a local temp folder first.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\run-and-capture.ps1 -Label gate2

param(
  [Parameter(Mandatory = $true)][string]$Label,
  [string]$RunDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-run"),
  [int]$WaitMs = 2500,
  [string]$DataDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-capture")
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))

& powershell -ExecutionPolicy Bypass -File (Join-Path $root "tools\build-local.ps1") | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "build failed" }

Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 400

if (Test-Path $RunDir) { Remove-Item $RunDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
Copy-Item (Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48\*") $RunDir -Recurse

# Scratch profile: a remembered account or saved position must never leak into a
# parity capture (the capture must show the untouched signed-out state).
if (-not (Test-Path $DataDir)) { New-Item -ItemType Directory -Force -Path $DataDir | Out-Null }
$env:HLM_DATA_DIR = $DataDir

Start-Process -FilePath (Join-Path $RunDir "HearthLiveMessenger.exe") -ArgumentList "--no-tray", "--no-placement", "--no-auto-signin"
Start-Sleep -Milliseconds $WaitMs

& powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "capture-window.ps1") -Label $Label -ProcessName HearthLiveMessenger | Select-Object -Last 3
