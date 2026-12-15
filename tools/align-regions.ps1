# For each named region, finds the (dx, dy) shift of our capture that best
# matches the reference, plus the mean/over-threshold counts at that shift.
# bbox comparison hides sub-pixel placement, this shows it directly.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\align-regions.ps1 -Ref ref.png -Ours ours.png

param(
  [Parameter(Mandatory = $true)][string]$Ref,
  [Parameter(Mandatory = $true)][string]$Ours,
  [int]$Threshold = 8,
  [int]$Range = 3
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$ourBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours).Path)

# Regions in window coordinates (x, y, w, h).
$regions = [ordered]@{
  'heading'      = @(112, 190, 80, 26)
  'body1'        = @(28, 218, 250, 18)
  'body2'        = @(28, 234, 80, 18)
  'combo-ph'     = @(46, 279, 130, 14)
  'pwd-ph'       = @(46, 313, 105, 14)
  'status-label' = @(40, 345, 60, 18)
  'available'    = @(118, 345, 52, 16)
  'cb1-label'    = @(62, 377, 80, 16)
  'cb2-label'    = @(62, 403, 132, 19)
  'cb3-label'    = @(62, 432, 134, 19)
  'forgot'       = @(43, 456, 126, 18)
  'button-text'  = @(132, 501, 44, 17)
  'footer-priv'  = @(16, 664, 100, 18)
  'footer-srv'   = @(130, 664, 74, 15)
}

"{0,-13} {1,-14} {2}" -f 'region', 'best shift', 'mean / over@best'

foreach ($k in $regions.Keys) {
  $r = $regions[$k]
  $x0 = $r[0]; $y0 = $r[1]; $w = $r[2]; $h = $r[3]
  $best = $null
  foreach ($dy in -$Range..$Range) {
    foreach ($dx in -$Range..$Range) {
      $sum = 0.0; $n = 0; $over = 0
      for ($y = 0; $y -lt $h; $y++) {
        for ($x = 0; $x -lt $w; $x++) {
          $bx = $x0 + $x + $dx; $by = $y0 + $y + $dy
          if ($bx -lt 0 -or $by -lt 0 -or $bx -ge 310 -or $by -ge 700) { continue }
          $ca = $refBmp.GetPixel($x0 + $x, $y0 + $y)
          $cb = $ourBmp.GetPixel($bx, $by)
          $d = [Math]::Max([Math]::Abs($ca.R - $cb.R),
               [Math]::Max([Math]::Abs($ca.G - $cb.G), [Math]::Abs($ca.B - $cb.B)))
          $sum += $d; $n++
          if ($d -gt $Threshold) { $over++ }
        }
      }
      $mean = $sum / $n
      if ($null -eq $best -or $mean -lt $best[0]) { $best = @($mean, $over, $dx, $dy, $n) }
    }
  }
  "{0,-13} {1,-14} {2:N2} / {3} of {4}" -f $k, ("({0},{1})" -f $best[2], $best[3]), $best[0], $best[1], $best[4]
}

$refBmp.Dispose(); $ourBmp.Dispose()
