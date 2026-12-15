# Builds the status menu plate: the client's dropdown (282x108, the part this
# client supports: four presence rows and "Sign out") with the labels removed.
# Icons, separators and the border stay; the app draws its own text.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-status-menu.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\states\menu-status_282x195.png"),
  [string]$OutFile = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\status-menu.png")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$w = 282
$h = 108
$plate = New-Object System.Drawing.Bitmap $w, $h
$g = [System.Drawing.Graphics]::FromImage($plate)
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle 0, 0, $w, $h), 'Pixel')
$g.Dispose()

# Clear the labels only; x=276 is inside the border and free of text.
$bands = @(@(4, 18), @(22, 36), @(41, 54), @(58, 75), @(84, 102))
foreach ($band in $bands) {
  for ($y = $band[0]; $y -le $band[1]; $y++) {
    $c = $plate.GetPixel(276, $y)
    for ($x = 27; $x -le 268; $x++) { $plate.SetPixel($x, $y, $c) }
  }
}

$out = [IO.Path]::GetFullPath($OutFile)
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null
$plate.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$plate.Dispose()
$src.Dispose()
Write-Host "wrote $out"
