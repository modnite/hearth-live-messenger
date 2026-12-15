# Measures the ink box of the typed username field in one of our captures.
# Usage: powershell -ExecutionPolicy Bypass -File tools\measure-typed-field.ps1 -Capture <png>

param(
  [Parameter(Mandatory = $true)][string]$Capture,
  [int]$X0 = 44, [int]$Y0 = 276, [int]$X1 = 260, [int]$Y1 = 300
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Capture))
$minx = 9999; $miny = 9999; $maxx = -1; $maxy = -1
for ($y = $Y0; $y -lt $Y1; $y++) {
  for ($x = $X0; $x -lt $X1; $x++) {
    $c = $img.GetPixel($x, $y)
    if ($c.R -lt 200 -or $c.G -lt 200 -or $c.B -lt 200) {
      if ($x -lt $minx) { $minx = $x }
      if ($x -gt $maxx) { $maxx = $x }
      if ($y -lt $miny) { $miny = $y }
      if ($y -gt $maxy) { $maxy = $y }
    }
  }
}
$img.Dispose()

Write-Host ("ink ({0},{1})-({2},{3})  w={4} h={5}" -f $minx, $miny, $maxx, $maxy, ($maxx - $minx + 1), ($maxy - $miny + 1))
