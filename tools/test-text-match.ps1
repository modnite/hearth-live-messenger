# Diagnostic: finds which GDI+ settings reproduce a text run in the reference.
# Renders a string with several font sizes, contrasts and string formats, then
# reports the pixel difference against a crop of the reference capture.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\test-text-match.ps1 -Text "Enter your password" -X 44 -Y 311 -W 166 -H 19 -Color 6D6D6D -Bg FFFFFF

param(
  [Parameter(Mandatory = $true)][string]$Text,
  [Parameter(Mandatory = $true)][int]$X,
  [Parameter(Mandatory = $true)][int]$Y,
  [Parameter(Mandatory = $true)][int]$W,
  [Parameter(Mandatory = $true)][int]$H,
  [string]$Color = "333333",
  [string]$Bg = "FFFFFF",
  [string]$Family = "Segoe UI",
  [string]$Sizes = "8,8.25,9",
  [string]$Contrasts = "0,1,2,3,4"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$refPath = Join-Path $PSScriptRoot "..\assets\reference\01_MSBLWindowClass_310x700.png"
$ref = [System.Drawing.Bitmap]::FromFile((Resolve-Path $refPath).Path)
$bgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Bg)
$fgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Color)

$crop = $ref.Clone((New-Object System.Drawing.Rectangle $X, $Y, $W, $H),
                   [System.Drawing.Imaging.PixelFormat]::Format32bppRgb)

function Compare-At($a, $b, $dx, $dy) {
  $sum = 0.0; $n = 0; $over = 0
  for ($y = 0; $y -lt $H; $y++) {
    for ($x = 0; $x -lt $W; $x++) {
      $ca = $a.GetPixel($x, $y)
      $bx = $x + $dx; $by = $y + $dy
      if ($bx -lt 0 -or $by -lt 0 -or $bx -ge $b.Width -or $by -ge $b.Height) { continue }
      $cb = $b.GetPixel($bx, $by)
      $d = [Math]::Max([Math]::Abs($ca.R - $cb.R),
           [Math]::Max([Math]::Abs($ca.G - $cb.G), [Math]::Abs($ca.B - $cb.B)))
      $sum += $d; $n++
      if ($d -gt 8) { $over++ }
    }
  }
  return @(($sum / $n), $over)
}

$results = @()

foreach ($size in $Sizes.Split(",")) {
  $px = [double]$size
  foreach ($contrast in $Contrasts.Split(",")) {
    foreach ($fmtKind in @("Typo", "Default")) {
      $bmp = New-Object System.Drawing.Bitmap 460, 60
      $g = [System.Drawing.Graphics]::FromImage($bmp)
      $g.Clear($bgc)
      $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
      $g.TextContrast = [int]$contrast
      $fontObj = New-Object System.Drawing.Font($Family, ([single]($px * 0.75)))
      $brush = New-Object System.Drawing.SolidBrush $fgc
      if ($fmtKind -eq "Typo") {
        $sf = [System.Drawing.StringFormat]::GenericTypographic
      } else {
        $sf = [System.Drawing.StringFormat]::GenericDefault
      }
      $g.DrawString($Text, $fontObj, $brush, [single]10, [single]10, $sf)
      $g.Dispose(); $fontObj.Dispose(); $brush.Dispose()

      # Align the render's ink origin with the reference text origin, then search
      # a one-pixel neighbourhood around that alignment.
      $inkX = -1; $inkY = -1
      for ($sy = 0; $sy -lt $bmp.Height -and $inkY -lt 0; $sy++) {
        for ($sx = 0; $sx -lt $bmp.Width; $sx++) {
          $c = $bmp.GetPixel($sx, $sy)
          $d = [Math]::Max([Math]::Abs($c.R - $bgc.R), [Math]::Max([Math]::Abs($c.G - $bgc.G), [Math]::Abs($c.B - $bgc.B)))
          if ($d -gt 6) { $inkX = $sx; $inkY = $sy; break }
        }
      }
      $best = $null
      foreach ($dy in -1..1) {
        foreach ($dx in -1..1) {
          $r = Compare-At $crop $bmp ($dx - $inkX) ($dy - $inkY)
          if ($null -eq $best -or $r[0] -lt $best[0]) { $best = @($r[0], $r[1], $dx, $dy) }
        }
      }
      $results += [pscustomobject]@{
        Size = $px; Contrast = $contrast; Format = $fmtKind
        Mean = [Math]::Round($best[0], 2); Over = $best[1]; Dx = $best[2]; Dy = $best[3]
      }
      $bmp.Dispose()
    }
  }
}

$results | Sort-Object Mean | Select-Object -First 10 | Format-Table -AutoSize
$crop.Dispose(); $ref.Dispose()
