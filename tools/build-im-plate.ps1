# Builds the conversation window's static chrome from the IM reference:
#   im-strip.png    the menu strip (Photos / Files / ... / Invite)
#   im-header.png   the sky band with the peer picture and the security note,
#                   with the reference contact's name and status removed so the
#                   app can draw the live peer.
#
# Both are cut 1:1 from states\im-1to1-with-message_485x422.png (frame offset 8,31).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-im-plate.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\states\im-1to1-with-message_485x422.png"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

function Cut([string]$name, [int]$cx, [int]$cy, [int]$w, [int]$h) {
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle ($cx + 8), ($cy + 31), $w, $h), 'Pixel')
  $g.Dispose()
  $path = Join-Path $out $name
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "wrote $path"
  return $path
}

Cut "im-strip.png" 0 5 469 30
$headerPath = Cut "im-header.png" 0 35 469 102

# Remove the reference contact's name and "(Available)" by interpolating across
# the text band; the rows above and below are the same sky gradient.
$loaded = [System.Drawing.Bitmap]::FromFile($headerPath)
$header = New-Object System.Drawing.Bitmap $loaded.Width, $loaded.Height, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$copy = [System.Drawing.Graphics]::FromImage($header)
$copy.DrawImageUnscaled($loaded, 0, 0)
$copy.Dispose()
$loaded.Dispose()
$x0 = 176; $x1 = 440; $y0 = 15; $y1 = 35
for ($x = $x0; $x -le $x1; $x++) {
  $top = $header.GetPixel($x, $y0 - 1)
  $bottom = $header.GetPixel($x, $y1 + 1)
  $span = ($y1 - $y0) + 2
  for ($y = $y0; $y -le $y1; $y++) {
    $t = ($y - ($y0 - 1)) / $span
    $r = [int][Math]::Round($top.R + ($bottom.R - $top.R) * $t)
    $g2 = [int][Math]::Round($top.G + ($bottom.G - $top.G) * $t)
    $b2 = [int][Math]::Round($top.B + ($bottom.B - $top.B) * $t)
    $header.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($r, $g2, $b2))
  }
}
$header.Save($headerPath, [System.Drawing.Imaging.ImageFormat]::Png)
$header.Dispose()

$src.Dispose()
Write-Host "header name band cleared"
