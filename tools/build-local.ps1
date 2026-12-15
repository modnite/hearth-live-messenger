# Builds from a local mirror of the workspace.
#
# MSBuild is unreliable when its obj folder lives on the SMB share (it loses
# generated markup caches and asset lists). This script mirrors the sources to
# %LOCALAPPDATA%\Temp\opencode\hlm-build, builds there, and copies the app output
# back so the capture scripts keep working.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-local.ps1

param(
  [string]$Mirror = (Join-Path $env:USERPROFILE "Desktop\hlm-build")
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))

if (-not (Test-Path $Mirror)) { New-Item -ItemType Directory -Force -Path $Mirror | Out-Null }

# Mirror sources only; bin/obj/assets stay out (assets are huge and the app embeds
# the ones it needs from src\...\Assets, which is copied with the sources).
$robocopyArgs = @(
  $root, $Mirror, "/MIR", "/XD", "bin", "obj", "TestResults", (Join-Path $root "assets"), (Join-Path $root "docs"), (Join-Path $root ".git"),
  "/XF", "*.user", "/NFL", "/NDL", "/NJH", "/NJS", "/R:2", "/W:1"
)
& robocopy @robocopyArgs | Out-Null
if ($LASTEXITCODE -gt 7) { throw "mirror failed with code $LASTEXITCODE" }

$output = & "C:\Program Files\dotnet\dotnet.exe" build (Join-Path $Mirror "HearthLiveMessenger.sln") -v q -m:1 2>&1
if ($LASTEXITCODE -ne 0) {
  $output | Select-Object -Last 12
  throw "build failed"
}

# Publish the app output back into the workspace so existing tooling finds it.
$from = Join-Path $Mirror "src\HearthLiveMessenger.App\bin\Debug\net48"
$to = Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48"
New-Item -ItemType Directory -Force -Path $to | Out-Null
& robocopy $from $to /MIR /NFL /NDL /NJH /NJS /R:2 /W:1 | Out-Null
if ($LASTEXITCODE -gt 7) { throw "copy back failed with code $LASTEXITCODE" }

$output | Select-Object -Last 3
