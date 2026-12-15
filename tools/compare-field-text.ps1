# Confirms the app's typed field text is byte-identical to a GDI+ DrawString render
# of the same string, i.e. that FieldTextOverlay really uses the client's rasteriser.
# Searches a +-2 px offset because render-text.ps1 crops with Half pixel offset.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\compare-field-text.ps1 -Capture <png> -Text testing

param(
  [Parameter(Mandatory = $true)][string]$Capture,
  [Parameter(Mandatory = $true)][string]$Text,
  [int]$InkX = 48,
  [int]$InkY = 281,
  [int]$W = 33,
  [int]$H = 10
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$work = Join-Path $env:TEMP "hlm-probe"
New-Item -ItemType Directory -Force -Path $work | Out-Null
Push-Location $work
try {
  & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "render-text.ps1") `
    -Text $Text -Size 11 -Color 000000 -W $W -H $H -InkX 0 -InkY 0 -Out "field-candidate.png" | Out-Null

  $img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Capture))
  $cand = [System.Drawing.Bitmap]::FromFile((Resolve-Path "field-candidate.png"))

  $best = $null
  foreach ($dy in -2..2) {
    foreach ($dx in -2..2) {
      $sum = 0; $max = 0; $same = 0; $n = 0
      for ($y = 0; $y -lt $H; $y++) {
        for ($x = 0; $x -lt $W; $x++) {
          $px = $InkX + $x + $dx
          $py = $InkY + $y + $dy
          if ($px -lt 0 -or $py -lt 0 -or $px -ge $img.Width -or $py -ge $img.Height) { continue }
          $a = $img.GetPixel($px, $py)
          $b = $cand.GetPixel($x, $y)
          $d = [Math]::Max([Math]::Abs($a.R - $b.R), [Math]::Max([Math]::Abs($a.G - $b.G), [Math]::Abs($a.B - $b.B)))
          $sum += $d; $n++
          if ($d -gt $max) { $max = $d }
          if ($d -eq 0) { $same++ }
        }
      }
      $mean = $sum / $n
      if ($best -eq $null -or $mean -lt $best.Mean) {
        $best = [pscustomobject]@{ Dx = $dx; Dy = $dy; Mean = $mean; Max = $max; Same = $same; Count = $n }
      }
    }
  }

  $img.Dispose(); $cand.Dispose()

  Write-Host ("field text: best offset ({0},{1})  mean {2}  max {3}  identical {4}/{5}" -f `
      $best.Dx, $best.Dy, [Math]::Round($best.Mean, 3), $best.Max, $best.Same, $best.Count)
  if ($best.Mean -ne 0) { exit 1 }
}
finally {
  Pop-Location
}
