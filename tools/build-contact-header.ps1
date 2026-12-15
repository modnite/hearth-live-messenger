# Builds the signed-in header band for the contact-list window: the client's sky
# and cloud art with the account name and personal message removed, so the app
# can draw the live values. The display-picture frame is kept; the silhouette
# inside is used when the account has no picture.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-contact-header.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\signed-in\01_MSBLWindowClass_310x700.png"),
  [string]$OutFile   = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\contact-header.png"),
  [int]$Height = 127
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
if ($src.Width -ne 310 -or $src.Height -ne 700) { throw "unexpected reference size $($src.Width)x$($src.Height)" }

# Client area starts at (8, 31) in the capture.
$header = New-Object System.Drawing.Bitmap 294, $Height
$g = [System.Drawing.Graphics]::FromImage($header)
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, 294, $Height), (New-Object System.Drawing.Rectangle 8, 31, 294, $Height), 'Pixel')
$g.Dispose()

# Remove the reference account's text by interpolating vertically across each
# text band. The rows above and below are the same smooth sky gradient, so the
# repair is invisible at 100 % zoom.
function Clear-Band([int]$x0, [int]$y0, [int]$x1, [int]$y1) {
  for ($x = $x0; $x -le $x1; $x++) {
    $top = $header.GetPixel($x, $y0 - 1)
    $bottom = $header.GetPixel($x, $y1 + 1)
    $span = ($y1 - $y0) + 2
    for ($y = $y0; $y -le $y1; $y++) {
      $t = ($y - ($y0 - 1)) / $span
      $r = [int][Math]::Round($top.R + ($bottom.R - $top.R) * $t)
      $gR = [int][Math]::Round($top.G + ($bottom.G - $top.G) * $t)
      $b = [int][Math]::Round($top.B + ($bottom.B - $top.B) * $t)
      $header.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($r, $gR, $b))
    }
  }
}

# Display name (client x 84..262, y 13..33) and personal message (x 84..222, y 39..57),
# including their dropdown arrows: those are drawn as controls over the band.
Clear-Band 84 13 262 33
Clear-Band 84 39 222 57

# The search cue is white-background text; blank the field interior but keep the
# ring and the magnifier glyph at its right end.
# Blank the cue with each row's own interior colour (sampled between the cue and
# the magnifier), so the field interior keeps the client's tint.
for ($y = 92; $y -le 111; $y++) {
  $c = $header.GetPixel(167, $y)
  for ($x = 22; $x -le 166; $x++) { $header.SetPixel($x, $y, $c) }
}

# The cue itself is baked 1:1 like the sign-in placeholders: its ClearType phase
# is not reproducible with DrawString.
$cue = New-Object System.Drawing.Bitmap 130, 14
$gc = [System.Drawing.Graphics]::FromImage($cue)
$gc.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, 130, 14), (New-Object System.Drawing.Rectangle (8 + 27), (31 + 94), 130, 14), 'Pixel')
$gc.Dispose()
$cuePath = Join-Path (Split-Path $OutFile) "placeholder-search.png"
$cue.Save($cuePath, [System.Drawing.Imaging.ImageFormat]::Png)
$cue.Dispose()
Write-Host "wrote $cuePath"

$out = [IO.Path]::GetFullPath($OutFile)
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null
$header.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$header.Dispose()
$src.Dispose()
Write-Host "wrote $out (294x$Height)"
