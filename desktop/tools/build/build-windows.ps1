# Builds the Windows release (Hearth-Live-Messenger-Setup.exe) on this PC (nigg10).
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File build-windows.ps1 -Ref <git ref> [-Work D:\hearth-desktop-build] [-Out <dir>]
# Needs: git, rustup (stable MSVC toolchain), Visual Studio Build Tools (C++), python (for the icon check, optional).
# The checkout and target dir stay in -Work between runs, so later builds only rebuild what changed.
param([Parameter(Mandatory)][string]$Ref, [string]$Work = "D:\hearth-desktop-build", [string]$Out = "")
$ErrorActionPreference = "Stop"
if (-not $Out) { $Out = Join-Path $Work "out" }
$src = Join-Path $Work "src"
if (-not (Test-Path $src)) { git clone -q https://github.com/modnite/hearth-live-messenger.git $src }
git -C $src fetch -q origin $Ref
git -C $src checkout -q --force FETCH_HEAD
Push-Location (Join-Path $src "desktop")
try {
    cargo build --release -p hearth-app -p hearth-launch
    if ($LASTEXITCODE) { throw "app build failed" }
    $env:HEARTH_PAYLOAD = "$PWD\target\release\hearth-app.exe"
    $env:HEARTH_LAUNCHER = "$PWD\target\release\hearth-launch.exe"
    $env:HEARTH_MEDIA = "$PWD\media\prebuilt\windows\hearthmedia.dll"
    $env:HEARTH_MEDIA_LICENSES = "$PWD\media\hearthmedia-licenses.txt"
    cargo test --release -p hearth-setup
    if ($LASTEXITCODE) { throw "installer test failed" }
    cargo build --release -p hearth-setup
    if ($LASTEXITCODE) { throw "installer build failed" }
    New-Item -ItemType Directory -Force $Out | Out-Null
    $setup = Join-Path $Out "Hearth-Live-Messenger-Setup.exe"
    Copy-Item target\release\hearth-setup.exe $setup -Force
    # skip the icon check where "python" is only the Microsoft Store placeholder (WindowsApps)
    $py = Get-Command python -ErrorAction SilentlyContinue
    if ($py -and $py.Source -notmatch "WindowsApps") {
        python -m pip install --quiet pefile 2>$null
        python tools\check_icons.py target\release\hearth-app.exe target\release\hearth-launch.exe $setup
        if ($LASTEXITCODE) { throw "icon check failed" }
    }
    Get-Item $setup | Format-Table Name, Length, LastWriteTime
} finally { Pop-Location }
