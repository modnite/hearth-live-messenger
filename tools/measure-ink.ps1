# Ink bounds of a rectangle region, used to place text/controls from a capture.
# Usage: powershell -ExecutionPolicy Bypass -File tools\measure-ink.ps1 -Source <png> -X0 84 -Y0 8 -X1 260 -Y1 40

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y1,
  [int]$Tolerance = 60
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$bg = $img.GetPixel($X1 - 1, $Y0)

$minx = 99999; $miny = 99999; $maxx = -1; $maxy = -1
for ($y = $Y0; $y -lt $Y1; $y++) {
  for ($x = $X0; $x -lt $X1; $x++) {
    $c = $img.GetPixel($x, $y)
    $d = [Math]::Max([Math]::Abs($c.R - $bg.R), [Math]::Max([Math]::Abs($c.G - $bg.G), [Math]::Abs($c.B - $bg.B)))
    if ($d -gt $Tolerance) {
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
