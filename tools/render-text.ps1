# Renders a string with the same GDI+ configuration GdiText uses and saves a PNG
# the size of a target region, with the ink starting at an exact pixel offset.
# Lets ascii-map.ps1 / fit-text.ps1 compare a reference crop against a synthetic
# render without any app build.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\render-text.ps1 `
#     -Text "Enter your password" -Size 10.667 -Contrast 2 `
#     -W 120 -H 20 -InkX 2 -InkY 4 -Out assets\reference\render-pwd.png

param(
  [Parameter(Mandatory = $true)][string]$Text,
  [Parameter(Mandatory = $true)][string]$Out,
  [double]$Size = 10.667,
  [int]$Contrast = 2,
  [string]$Hint = "ClearTypeGridFit",
  [string]$Family = "Segoe UI",
  [string]$Color = "6D6D6D",
  [string]$Bg = "FFFFFF",
  [string]$Format = "Typo",
  [double]$Phase = 0,
  [int]$W = 120,
  [int]$H = 20,
  [int]$InkX = 0,
  [int]$InkY = 0,
  [string]$PixelOffset = "Half"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$bgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Bg)
$fgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Color)

$big = New-Object System.Drawing.Bitmap 640, 90
$g = [System.Drawing.Graphics]::FromImage($big)
$g.Clear($bgc)
$g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]$Hint
$g.TextContrast = $Contrast
$font = New-Object System.Drawing.Font($Family, ([single]($Size * 0.75)))
$brush = New-Object System.Drawing.SolidBrush $fgc
if ($Format -eq "Typo") { $sf = [System.Drawing.StringFormat]::GenericTypographic }
else { $sf = [System.Drawing.StringFormat]::GenericDefault }
$g.DrawString($Text, $font, $brush, [single](20 + $Phase), [single]20, $sf)
$g.Dispose(); $font.Dispose(); $brush.Dispose()

# Ink bounds against the background colour.
$minx = 9999; $miny = 9999; $maxx = -1; $maxy = -1
for ($py = 0; $py -lt $big.Height; $py++) {
  for ($px = 0; $px -lt $big.Width; $px++) {
    $c = $big.GetPixel($px, $py)
    $d = [Math]::Max([Math]::Abs($c.R - $bgc.R), [Math]::Max([Math]::Abs($c.G - $bgc.G), [Math]::Abs($c.B - $bgc.B)))
    if ($d -gt 6) {
      if ($px -lt $minx) { $minx = $px }
      if ($px -gt $maxx) { $maxx = $px }
      if ($py -lt $miny) { $miny = $py }
      if ($py -gt $maxy) { $maxy = $py }
    }
  }
}

$canvas = New-Object System.Drawing.Bitmap $W, $H
$g2 = [System.Drawing.Graphics]::FromImage($canvas)
$g2.Clear($bgc)
$g2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::$PixelOffset
$g2.DrawImage($big,
  (New-Object System.Drawing.Rectangle ($InkX - $minx), ($InkY - $miny), $big.Width, $big.Height),
  (New-Object System.Drawing.Rectangle 0, 0, $big.Width, $big.Height),
  [System.Drawing.GraphicsUnit]::Pixel)
$g2.Dispose()

$canvas.Save((Join-Path (Get-Location) $Out), [System.Drawing.Imaging.ImageFormat]::Png)
$canvas.Dispose(); $big.Dispose()
"wrote $Out  ink origin {0},{1} ink {2}x{3}" -f $minx, $miny, ($maxx - $minx + 1), ($maxy - $miny + 1)
