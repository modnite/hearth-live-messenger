# Prints column runs of non-background pixels inside a rectangle, so text and
# glyph extents can be found on a flat background.
# Usage: powershell -ExecutionPolicy Bypass -File tools\column-runs.ps1 -Source <png> -X0 16 -Y0 90 -X1 182 -Y1 112

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y1,
  [int]$Tolerance = 20
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$bg = $img.GetPixel($X1 - 1, $Y0)

$runs = @()
$start = -1
for ($x = $X0; $x -le $X1; $x++) {
  $hit = $false
  if ($x -lt $X1) {
    for ($y = $Y0; $y -lt $Y1; $y++) {
      $c = $img.GetPixel($x, $y)
      $d = [Math]::Max([Math]::Abs($c.R - $bg.R), [Math]::Max([Math]::Abs($c.G - $bg.G), [Math]::Abs($c.B - $bg.B)))
      if ($d -gt $Tolerance) { $hit = $true; break }
    }
  }
  if ($hit -and $start -lt 0) { $start = $x }
  if (-not $hit -and $start -ge 0) { $runs += ("{0}..{1}" -f $start, ($x - 1)); $start = -1 }
}
$img.Dispose()
Write-Host ("runs: " + ($runs -join ", "))
