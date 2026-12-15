# Compares the client's typed text (captured from its DirectUI search box) with a
# GDI+ DrawString render, to decide which rasteriser the field text must use.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\compare-typed-text.ps1

param(
  [string]$Ref = (Join-Path $env:TEMP "hlm-probe\search-typed2.png"),
  [string]$Text = "testing",
  [int]$InkX = 11,
  [int]$InkY = 11,
  [int]$W = 36,
  [int]$H = 12
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

if (-not (Test-Path $Ref)) { throw "reference crop not found: $Ref" }

# Render candidates and keep the closest one, so a size change shows up as a rise
# in the difference rather than silently comparing mismatched boxes.
$work = Join-Path $env:TEMP "hlm-probe"
New-Item -ItemType Directory -Force -Path $work | Out-Null
Push-Location $work
try {
  $best = $null
  foreach ($size in 11, 12) {
    $out = "candidate-$size.png"
    & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "render-text.ps1") `
      -Text $Text -Size $size -Color 000000 -W $W -H $H -InkX 0 -InkY 0 -Out $out | Out-Null

    $img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref))
    $cand = [System.Drawing.Bitmap]::FromFile((Resolve-Path $out))
    $sum = 0; $max = 0; $same = 0; $n = 0
    for ($y = 0; $y -lt $H; $y++) {
      for ($x = 0; $x -lt $W; $x++) {
        $a = $img.GetPixel($InkX + $x, $InkY + $y)
        $b = $cand.GetPixel($x, $y)
        $d = [Math]::Max([Math]::Abs($a.R - $b.R), [Math]::Max([Math]::Abs($a.G - $b.G), [Math]::Abs($a.B - $b.B)))
        $sum += $d; $n++
        if ($d -gt $max) { $max = $d }
        if ($d -eq 0) { $same++ }
      }
    }
    $img.Dispose(); $cand.Dispose()

    $mean = [Math]::Round($sum / $n, 3)
    Write-Host ("size {0}: mean {1}  max {2}  identical {3}/{4}" -f $size, $mean, $max, $same, $n)
    if ($best -eq $null -or $mean -lt $best.Mean) {
      $best = [pscustomobject]@{ Size = $size; Mean = $mean; Max = $max; Same = $same; Count = $n }
    }
  }

  Write-Host ("best: {0}px  mean {1}  max {2}  identical {3}/{4}" -f $best.Size, $best.Mean, $best.Max, $best.Same, $best.Count)
  if ($best.Mean -ne 0) { exit 1 }
}
finally {
  Pop-Location
}
