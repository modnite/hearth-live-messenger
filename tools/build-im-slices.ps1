# Splits the conversation menu strip into stretchable slices so the window
# survives resizing: a fixed left part with the labels, a fixed right tail,
# and a 1 px column between them that is tiled.
#
# The header band and the composer toolbar are built by tools\build-im-band.ps1.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-im-slices.ps1

param(
  [string]$DmReference = (Join-Path $PSScriptRoot "..\assets\reference\states\im-1to1-with-message_485x422.png"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $DmReference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

function Cut([string]$name, [int]$cx, [int]$cy, [int]$w, [int]$h) {
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  # Frame offset (8, 31) for the capture.
  $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle ($cx + 8), ($cy + 31), $w, $h), 'Pixel')
  $g.Dispose()
  $path = Join-Path $out $name
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "wrote $path"
}

# Menu strip: labels up to "Invite" (x 0..400), the ">>" + window + arrow tail.
# The ">>" ink is x 406..413, so the cut sits at 400 to keep it whole.
Cut "im-strip-left.png" 0 0 400 30
Cut "im-strip-tail.png" 400 0 69 30
Cut "im-strip-mid.png" 400 0 1 30

$src.Dispose()
