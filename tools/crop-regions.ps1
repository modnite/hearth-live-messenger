# Cuts zoomed region crops out of a reference capture so the chrome can be
# measured (used for the contact list). Writes <name>-<y0>-<y1>.png at 2x.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\crop-regions.ps1 -Source <png> -Out <dir> -Regions "header:0:130","list:130:440"

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][string]$Out,
  [string]$Regions = "header:0:130",
  [int]$Left = 0,
  [int]$Right = 310,
  [int]$Scale = 2
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
New-Item -ItemType Directory -Force -Path $Out | Out-Null

foreach ($spec in $Regions.Split(",")) {
  $parts = $spec.Split(":")
  $name = $parts[0]
  $y0 = [int]$parts[1]
  $y1 = [int]$parts[2]
  $w = $Right - $Left
  $h = $y1 - $y0

  $crop = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($crop)
  $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle $Left, $y0, $w, $h), [System.Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()

  $scaled = New-Object System.Drawing.Bitmap ($w * $Scale), ($h * $Scale)
  $g2 = [System.Drawing.Graphics]::FromImage($scaled)
  $g2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
  $g2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
  $g2.DrawImage($crop, 0, 0, $scaled.Width, $scaled.Height)
  $g2.Dispose()

  $path = Join-Path $Out ("{0}-{1}-{2}.png" -f $name, $y0, $y1)
  $scaled.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $scaled.Dispose(); $crop.Dispose()
  Write-Host ("wrote {0}  {1}x{2} @{3}x" -f $path, $w, $h, $Scale)
}

$src.Dispose()
