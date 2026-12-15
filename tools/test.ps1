# Runs the unit tests with the test output redirected to a local folder.
#
# Why: this workspace lives on an SMB share (V: -> \\192.168.1.155\config). The .NET Framework
# refuses to load assemblies from a network location (HRESULT 0x80131515), so vstest cannot
# discover the MSTest adapter there. Compiling happens in place; only the test binaries and
# their adapter move to %TEMP%.
#
# Usage:  powershell -ExecutionPolicy Bypass -File tools\test.ps1

param(
  [string]$Filter,
  [switch]$NoBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $env:TEMP ("hlm-test-" + $env:USERNAME)
$project = Join-Path $root "tests\HearthLiveMessenger.Tests\HearthLiveMessenger.Tests.csproj"
$dotnet = "C:\Program Files\dotnet\dotnet.exe"
if (-not (Test-Path $dotnet)) { $dotnet = "dotnet" }

$args = @("test", $project, "/p:HLM_LOCAL_OUTPUT=$out\", "--nologo", "-v", "q")
if ($NoBuild) { $args += "--no-build" }
if ($Filter) { $args += @("--filter", $Filter) }

Write-Host "output: $out"
& $dotnet @args
exit $LASTEXITCODE
