# Builds the signed-out "plate": the client-area background art of the real
# Windows Live Messenger, with every live control and text line removed.
#
# The plate is 294x661 (the client area at 100 % DPI) and is drawn from the
# reference capture `01_MSBLWindowClass_310x700.png`. It keeps the sky/ray art,
# the display-picture frame and the help glyph (static for the signed-out
# state); the heading, body copy, card, fields, button and footer links are
# blanked so the app can draw real controls on top.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-plate.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\01_MSBLWindowClass_310x700.png"),
  [string]$OutFile   = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\signin-plate.png")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
if ($src.Width -ne 310 -or $src.Height -ne 700) { throw "unexpected reference size $($src.Width)x$($src.Height)" }

# Standard frame at 100 % DPI: 8 px side/bottom borders, 31 px caption.
$plate = New-Object System.Drawing.Bitmap 294, 661
$g = [System.Drawing.Graphics]::FromImage($plate)
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, 294, 661), (New-Object System.Drawing.Rectangle 8, 31, 294, 661), 'Pixel')

$white = [System.Drawing.Brushes]::White
# Everything between the sky art and the bottom wash is plain white; blank the
# text/card/button band so WPF renders those itself.
$g.FillRectangle($white, 0, 141, 294, 371)

# Footer links sit on the bottom wash: repaint each row with the text-free
# colour sampled at the right edge (the wash has no horizontal variation).
# The 1 px separator rule lives at x 114..116 and is left untouched so its
# anti-aliased pixels stay exactly as captured.
for ($y = 629; $y -le 656; $y++) {
  $c = $src.GetPixel(288, 31 + $y)
  $b = New-Object System.Drawing.SolidBrush $c
  $g.FillRectangle($b, 0, $y, 114, 1)
  $g.FillRectangle($b, 117, $y, 232 - 117, 1)
  $b.Dispose()
}

$g.Dispose()
$out = [IO.Path]::GetFullPath($OutFile)
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null
$plate.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$plate.Dispose()
$src.Dispose()
Write-Host "wrote $out"
