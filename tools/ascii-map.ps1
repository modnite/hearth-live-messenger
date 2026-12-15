# ASCII pixel map of a region, for close comparison of two captures.
# Bands: ' ' >245 luminance, '.' 200-245, ':' 150-200, 'o' 100-150, '#' <100.
# Note: PowerShell variables are case-insensitive, so loop counters use px/py
# and the region is x0/y0/wd/ht to avoid clobbering the parameters.
param(
  [Parameter(Mandatory = $true)][string]$Ours,
  [int]$X = 44,
  [int]$Y = 276,
  [int]$W = 40,
  [int]$H = 22,
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$ourBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours).Path)

$x0 = $X; $y0 = $Y; $wd = $W; $ht = $H

function Sym($c) {
  $l = 0.299 * $c.R + 0.587 * $c.G + 0.114 * $c.B
  if ($l -gt 245) { return ' ' }
  if ($l -gt 200) { return '.' }
  if ($l -gt 150) { return ':' }
  if ($l -gt 100) { return 'o' }
  return '#'
}

"ref {0}x{1}  ours {2}x{3}  region {4},{5} {6}x{7}" -f $refBmp.Width, $refBmp.Height, $ourBmp.Width, $ourBmp.Height, $x0, $y0, $wd, $ht

"     " + (($x0..($x0 + $wd - 1) | ForEach-Object { if ($_ % 10 -eq 0) { "|" } else { " " } }) -join '')

for ($py = $y0; $py -lt $y0 + $ht; $py++) {
  $line = ""
  for ($px = $x0; $px -lt $x0 + $wd; $px++) {
    $line += (Sym ($refBmp.GetPixel($px, $py)))
  }
  "ref {0,3} {1}" -f $py, $line
}

""

for ($py = $y0; $py -lt $y0 + $ht; $py++) {
  $line = ""
  for ($px = $x0; $px -lt $x0 + $wd; $px++) {
    $line += (Sym ($ourBmp.GetPixel($px, $py)))
  }
  "our {0,3} {1}" -f $py, $line
}

$refBmp.Dispose(); $ourBmp.Dispose()
