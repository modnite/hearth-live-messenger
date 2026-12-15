# Prints ink bounding boxes for named regions in two captures, so element
# positions can be compared numerically.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\measure-regions.ps1 -Ref ref.png -Ours ours.png [-Threshold 200]

param(
  [Parameter(Mandatory = $true)][string]$Ref,
  [Parameter(Mandatory = $true)][string]$Ours,
  [int]$Threshold = 200
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$ourBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours).Path)

$regions = [ordered]@{
  'heading'      = @(100, 188, 240, 216)
  'body1'        = @(15, 216, 292, 236)
  'body2'        = @(15, 236, 240, 254)
  'combo-text'   = @(50, 276, 210, 297)
  'pwd-text'     = @(50, 312, 210, 331)
  'status-label' = @(40, 344, 102, 362)
  'badge'        = @(96, 343, 124, 363)
  'available'    = @(118, 344, 174, 362)
  'cb1-label'    = @(62, 375, 160, 394)
  'cb2-label'    = @(62, 401, 210, 420)
  'cb3-label'    = @(62, 430, 210, 449)
  'forgot'       = @(40, 455, 180, 474)
  'button-text'  = @(128, 500, 190, 517)
  'footer-priv'  = @(12, 660, 118, 686)
  'footer-sep'   = @(118, 660, 130, 686)
  'footer-srv'   = @(128, 660, 215, 686)
  'card-top'     = @(30, 265, 280, 274)
  'combo-border' = @(35, 270, 275, 302)
}

function InkBox($bmp, $r) {
  $x0 = $r[0]; $y0 = $r[1]; $x1 = $r[2]; $y1 = $r[3]
  $minx = 99999; $maxx = -1; $miny = 99999; $maxy = -1
  for ($y = $y0; $y -le $y1; $y++) {
    for ($x = $x0; $x -le $x1; $x++) {
      $c = $bmp.GetPixel($x, $y)
      $lum = 0.299 * $c.R + 0.587 * $c.G + 0.114 * $c.B
      if ($lum -lt $Threshold) {
        if ($x -lt $minx) { $minx = $x }; if ($x -gt $maxx) { $maxx = $x }
        if ($y -lt $miny) { $miny = $y }; if ($y -gt $maxy) { $maxy = $y }
      }
    }
  }
  if ($maxx -lt 0) { return $null }
  return @($minx, $miny, $maxx, $maxy)
}

"{0,-13} {1,-22} {2,-22} {3}" -f 'region', 'ref  (x0,y0,x1,y1)', 'ours (x0,y0,x1,y1)', 'delta'
foreach ($k in $regions.Keys) {
  $r = InkBox $refBmp $regions[$k]
  $o = InkBox $ourBmp $regions[$k]
  if ($null -eq $r -or $null -eq $o) { "{0,-13} {1}" -f $k, 'empty'; continue }
  $sgn = { param($v) if ($v -ge 0) { "+$v" } else { "$v" } }
  $d = (& $sgn ($o[0]-$r[0])) + ',' + (& $sgn ($o[1]-$r[1])) + ',' + (& $sgn ($o[2]-$r[2])) + ',' + (& $sgn ($o[3]-$r[3]))
  "{0,-13} {1,-22} {2,-22} {3}" -f $k, ($r -join ','), ($o -join ','), $d
}

$refBmp.Dispose(); $ourBmp.Dispose()
