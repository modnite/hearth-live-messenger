# Ink bounds of dark pixels (text) in a rectangle, absolute threshold.
# Usage: powershell -ExecutionPolicy Bypass -File tools\measure-dark.ps1 -Source <png> -X0 92 -Y0 72 -X1 212 -Y1 88

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y1,
  [int]$Threshold = 120
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$minx = 99999; $miny = 99999; $maxx = -1; $maxy = -1
for ($y = $Y0; $y -lt $Y1; $y++) {
  for ($x = $X0; $x -lt $X1; $x++) {
    $c = $img.GetPixel($x, $y)
    if ($c.R -lt $Threshold -and $c.G -lt $Threshold -and $c.B -lt $Threshold) {
      if ($x -lt $minx) { $minx = $x }
      if ($x -gt $maxx) { $maxx = $x }
      if ($y -lt $miny) { $miny = $y }
      if ($y -gt $maxy) { $maxy = $y }
    }
  }
}
$img.Dispose()

if ($maxx -lt 0) { Write-Host "no ink"; exit 0 }
Write-Host ("ink ({0},{1})-({2},{3})  w={4} h={5}" -f $minx, $miny, $maxx, $maxy, ($maxx - $minx + 1), ($maxy - $miny + 1))
