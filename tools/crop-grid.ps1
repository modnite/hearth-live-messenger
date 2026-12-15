# Crops a PNG region, scales it, and overlays a labelled pixel grid.
# Used to measure exact geometry of the real Windows Live Messenger UI.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\crop-grid.ps1 -In x.png -X 0 -Y 0 -W 100 -H 80 -Scale 4 -Out crop.png

param(
  [Parameter(Mandatory = $true)][string]$In,
  [int]$X = 0,
  [int]$Y = 0,
  [Parameter(Mandatory = $true)][int]$W,
  [Parameter(Mandatory = $true)][int]$H,
  [int]$Scale = 4,
  [Parameter(Mandatory = $true)][string]$Out,
  [int]$Grid = 10
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Image]::FromFile((Resolve-Path $In))
$bmp = New-Object System.Drawing.Bitmap ($W * $Scale), ($H * $Scale)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.InterpolationMode = 'NearestNeighbor'
$g.PixelOffsetMode = 'Half'
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, ($W * $Scale), ($H * $Scale)), (New-Object System.Drawing.Rectangle $X, $Y, $W, $H), 'Pixel')

$pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(120, 255, 0, 0)), 1
$font = New-Object System.Drawing.Font "Consolas", 7
$brush = [System.Drawing.Brushes]::Red
for ($i = 0; $i -le $W; $i += $Grid) {
  $px = $i * $Scale
  $g.DrawLine($pen, $px, 0, $px, $H * $Scale)
  $g.DrawString([string]($X + $i), $font, $brush, $px + 1, 1)
}
for ($j = 0; $j -le $H; $j += $Grid) {
  $py = $j * $Scale
  $g.DrawLine($pen, 0, $py, $W * $Scale, $py)
  $g.DrawString([string]($Y + $j), $font, $brush, 1, $py + 1)
}
$g.Dispose()
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
$src.Dispose()
Write-Host "wrote $Out"
