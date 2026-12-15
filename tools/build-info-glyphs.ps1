# Cuts the small chrome glyphs used by the contact-list info bar (the blue
# information icon and the close button) from the signed-in reference.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-info-glyphs.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\signed-in\01_MSBLWindowClass_310x700.png"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

function Cut([string]$name, [int]$x, [int]$y, [int]$w, [int]$h) {
  # Coordinates are client pixels; the capture frame offset is (8, 31).
  $crop = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($crop)
  $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle ($x + 8), ($y + 31), $w, $h), 'Pixel')
  $g.Dispose()
  $path = Join-Path $out $name
  $crop.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $crop.Dispose()
  Write-Host "wrote $path"
}

Cut "info-icon.png" 9 131 14 14
Cut "info-close.png" 269 131 8 8

# The bar itself: 294x41 plate with the text removed. Each row is filled with the
# colour at its right end, where the bar has no content.
$bar = New-Object System.Drawing.Bitmap 280, 36
$gb = [System.Drawing.Graphics]::FromImage($bar)
$gb.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, 280, 60), (New-Object System.Drawing.Rectangle (7 + 8), (129 + 31), 280, 36), "Pixel")
$gb.Dispose()
# Blank the text and the close button only: each row keeps its own colour,
# sampled between the text and the right border, so the rounded corners and the
# 1 px outline survive.
for ($y = 0; $y -lt 36; $y++) {
  $c = $bar.GetPixel(278, $y)
  for ($x = 18; $x -le 277; $x++) { $bar.SetPixel($x, $y, $c) }
}
$barPath = Join-Path $out "info-bar.png"
$bar.Save($barPath, [System.Drawing.Imaging.ImageFormat]::Png)
$bar.Dispose()
Write-Host "wrote $barPath"

$src.Dispose()
