# Builds the solution reliably on the SMB workspace.
#
# MSBuild occasionally loses generated WPF files here (duplicate app.baml) and
# keeps a stale resource list when PNGs are added, so the app project's obj
# folder is cleared first. Safe to run any time.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build.ps1 [-Quiet]

param(
  [switch]$Quiet
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$obj = Join-Path $root "src\HearthLiveMessenger.App\obj"
if (Test-Path $obj) { Remove-Item $obj -Recurse -Force -ErrorAction SilentlyContinue }

$args = @("build", (Join-Path $root "HearthLiveMessenger.sln"), "-v", "q", "-m:1")
# The SMB share occasionally loses obj files mid-build; retry before failing.
$output = $null
for ($attempt = 1; $attempt -le 3; $attempt++) {
  $output = & "C:\Program Files\dotnet\dotnet.exe" @args 2>&1
  if ($LASTEXITCODE -eq 0) { break }
  New-Item -ItemType Directory -Force -Path (Join-Path $obj "Debug\net48") -ErrorAction SilentlyContinue | Out-Null
  Start-Sleep -Milliseconds 800
}
if ($LASTEXITCODE -ne 0) {
  $output | Select-Object -Last 12
  throw "build failed"
}
if (-not $Quiet) { $output | Select-Object -Last 3 }
