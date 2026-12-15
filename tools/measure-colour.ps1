# Bounding box of pixels matching a colour test, for locating badges in a capture.
# Usage: powershell -ExecutionPolicy Bypass -File tools\measure-colour.ps1 -Source <png> -X0 8 -Y0 320 -X1 160 -Y1 365 -Kind green

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y1,
  [ValidateSet("green", "red", "orange", "grey", "dark")]
  [string]$Kind = "green"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$minx = 99999; $miny = 99999; $maxx = -1; $maxy = -1

for ($y = $Y0; $y -lt $Y1; $y++) {
  for ($x = $X0; $x -lt $X1; $x++) {
    $c = $img.GetPixel($x, $y)
    $hit = $false
    switch ($Kind) {
      "green"  { $hit = $c.G -gt 150 -and $c.R -lt 150 -and $c.B -lt 150 }
      "red"    { $hit = $c.R -gt 150 -and $c.G -lt 130 -and $c.B -lt 130 }
      "orange" { $hit = $c.R -gt 180 -and $c.G -gt 110 -and $c.G -lt 200 -and $c.B -lt 110 }
      "grey"   { $hit = [Math]::Abs($c.R - $c.G) -lt 12 -and [Math]::Abs($c.G - $c.B) -lt 12 -and $c.R -gt 120 -and $c.R -lt 220 }
      "dark"   { $hit = $c.R -lt 120 -and $c.G -lt 120 -and $c.B -lt 120 }
    }
    if ($hit) {
      if ($x -lt $minx) { $minx = $x }
      if ($x -gt $maxx) { $maxx = $x }
      if ($y -lt $miny) { $miny = $y }
      if ($y -gt $maxy) { $maxy = $y }
    }
  }
}
$img.Dispose()

if ($maxx -lt 0) { Write-Host "no match"; exit 0 }
Write-Host ("match ({0},{1})-({2},{3})  w={4} h={5}" -f $minx, $miny, $maxx, $maxy, ($maxx - $minx + 1), ($maxy - $miny + 1))
