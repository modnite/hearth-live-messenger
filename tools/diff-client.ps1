# Compares the client area of two 310x700 window captures and writes a heat map.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\diff-client.ps1 -Ref ref.png -Ours ours.png -Out heat.png

param(
  [Parameter(Mandatory = $true)][string]$Ref,
  [Parameter(Mandatory = $true)][string]$Ours,
  [string]$Out = "",
  [int]$Threshold = 8
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$ourBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours).Path)
if ($refBmp.Width -ne 310 -or $refBmp.Height -ne 700) { throw "ref is $($refBmp.Width)x$($refBmp.Height), expected 310x700" }
if ($ourBmp.Width -ne 310 -or $ourBmp.Height -ne 700) { throw "ours is $($ourBmp.Width)x$($ourBmp.Height), expected 310x700" }

$w = 294; $h = 661     # client area at 100 % DPI
$heat = New-Object System.Drawing.Bitmap $w, $h

$sum = 0L; $n = 0L; $over = 0L; $max = 0
$overByRegion = [ordered]@{ "sky/header" = 0; "text top" = 0; "card" = 0; "button" = 0; "footer" = 0; "other" = 0 }

for ($y = 0; $y -lt $h; $y++) {
  for ($x = 0; $x -lt $w; $x++) {
    $ca = $refBmp.GetPixel(8 + $x, 31 + $y)
    $cb = $ourBmp.GetPixel(8 + $x, 31 + $y)
    $dr = [Math]::Abs($ca.R - $cb.R)
    $dg = [Math]::Abs($ca.G - $cb.G)
    $db = [Math]::Abs($ca.B - $cb.B)
    $d = [Math]::Max($dr, [Math]::Max($dg, $db))
    $sum += $dr + $dg + $db
    $n += 3
    if ($d -gt $max) { $max = $d }
    if ($d -gt $Threshold) {
      $over++
      if ($y -lt 141) { $overByRegion["sky/header"]++ }
      elseif ($y -lt 238) { $overByRegion["text top"]++ }
      elseif ($y -lt 460) { $overByRegion["card"]++ }
      elseif ($y -lt 500) { $overByRegion["button"]++ }
      elseif ($y -ge 620) { $overByRegion["footer"]++ }
      else { $overByRegion["other"]++ }
      $r = [Math]::Min(255, $d * 3)
      $heat.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, 255, 255 - $r, 255 - $r))
    } else {
      $v = 235 - [Math]::Min(60, $d * 4)
      $heat.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $v, $v, $v))
    }
  }
}

$refBmp.Dispose(); $ourBmp.Dispose()
if ($Out) { $heat.Save([IO.Path]::GetFullPath($Out), [System.Drawing.Imaging.ImageFormat]::Png); Write-Host "heat -> $Out" }
$heat.Dispose()

"mean abs diff : {0:N2} / 255" -f ($sum / $n)
"max diff      : $max"
"pixels > $Threshold : $over ({0:N2} %)" -f (100.0 * $over / ($w * $h))
$overByRegion.GetEnumerator() | Sort-Object Value -Descending | ForEach-Object { "  {0,-12} {1}" -f $_.Key, $_.Value }
