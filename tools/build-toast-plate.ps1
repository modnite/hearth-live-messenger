# Builds the toast plate: the client's notification popup (219x134) with the
# sender line and message removed, so the app can draw live text. The title and
# logo are kept; the baked "Windows Live Messenger" title is cleared so the app
# draws "Hearth Live Messenger" live in the same place.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-toast-plate.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\states\toast-incoming-message_219x134.png"),
  [string]$OutFile = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\toast-plate.png")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$plate = New-Object System.Drawing.Bitmap 219, 134
$g = [System.Drawing.Graphics]::FromImage($plate)
$g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, 219, 134), (New-Object System.Drawing.Rectangle 0, 0, 219, 134), 'Pixel')
$g.Dispose()

# The plate is a vertical gradient with no horizontal variation at x=190.
function Clear-Rows([int]$x0, [int]$x1, [int]$y0, [int]$y1) {
  for ($y = $y0; $y -le $y1; $y++) {
    $c = $plate.GetPixel(190, $y)
    for ($x = $x0; $x -le $x1; $x++) { $plate.SetPixel($x, $y, $c) }
  }
}

# Baked title text. Sampled from x=180, clear of both the text and the X glyph.
function Clear-RowsFrom([int]$sx, [int]$x0, [int]$x1, [int]$y0, [int]$y1) {
  for ($y = $y0; $y -le $y1; $y++) {
    $c = $plate.GetPixel($sx, $y)
    for ($x = $x0; $x -le $x1; $x++) { $plate.SetPixel($x, $y, $c) }
  }
}
Clear-RowsFrom 180 36 175 16 31

# Sender line + message, and the Options link.
Clear-Rows 12 206 50 98
Clear-Rows 12 206 103 124

$out = [IO.Path]::GetFullPath($OutFile)
New-Item -ItemType Directory -Force -Path (Split-Path $out) | Out-Null
$plate.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$plate.Dispose()
$src.Dispose()
Write-Host "wrote $out"
