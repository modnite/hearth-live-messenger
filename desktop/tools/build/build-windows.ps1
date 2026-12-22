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
    # Every step names all three packages, so the libraries they share are built once with the same options.
    # Naming only the package being built made cargo build 160 of them a second time for the installer. The last step
    # names all three programs again for the same reason; the first two are already done by then.
    $all = "-p", "hearth-app", "-p", "hearth-launch", "-p", "hearth-setup"
    # Our own crates always start clean (the libraries stay cached). Cargo goes by file dates, so if another checkout
    # ever builds into this target folder, its screens or code could end up in the release without any error.
    cargo clean --release -p hearth-ui -p hearth-core -p hearth-call @all
    if ($LASTEXITCODE) { throw "clean failed" }
    cargo build --release @all --bin hearth-app --bin hearth-launch
    if ($LASTEXITCODE) { throw "app build failed" }
    # The installer packs copies: the next cargo command puts the originals in place again while the installer is
    # already reading them, and Windows then refuses ("Access is denied") on a drive without hard links (exFAT).
    $pack = Join-Path $Work "pack"
    New-Item -ItemType Directory -Force $pack | Out-Null
    Copy-Item target\release\hearth-app.exe, target\release\hearth-launch.exe $pack -Force
    $env:HEARTH_PAYLOAD = Join-Path $pack "hearth-app.exe"
    $env:HEARTH_LAUNCHER = Join-Path $pack "hearth-launch.exe"
    $env:HEARTH_MEDIA = "$PWD\media\prebuilt\windows\hearthmedia.dll"
    $env:HEARTH_MEDIA_LICENSES = "$PWD\media\hearthmedia-licenses.txt"
    cargo build --release @all --bin hearth-app --bin hearth-launch --bin hearth-setup
    if ($LASTEXITCODE) { throw "installer build failed" }
    # the finished installer unpacks itself in memory and checks all four files are in it
    $check = Start-Process target\release\hearth-setup.exe -ArgumentList "--check" -Wait -PassThru
    if ($check.ExitCode) { throw "installer check failed" }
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
