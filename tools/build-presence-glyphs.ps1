# Cuts the four presence glyphs out of the status-menu capture and removes the
# menu background so they sit on the contact list's white rows.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-presence-glyphs.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\states\menu-status_282x195.png"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

# Row tops measured from the capture (labels and icons share each row).
$rows = @(
  @{ File = "presence-online.png";  Y = 4 },
  @{ File = "presence-busy.png";    Y = 23 },
  @{ File = "presence-away.png";    Y = 42 },
  @{ File = "presence-offline.png"; Y = 61 }
)

foreach ($row in $rows) {
  # Background sampled just left of the icon.
  $bg = $src.GetPixel(3, $row.Y + 8)
  $crop = New-Object System.Drawing.Bitmap 16, 16, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  for ($y = 0; $y -lt 16; $y++) {
    for ($x = 0; $x -lt 16; $x++) {
      $c = $src.GetPixel(7 + $x, $row.Y + $y)
      $d = [Math]::Max([Math]::Abs($c.R - $bg.R), [Math]::Max([Math]::Abs($c.G - $bg.G), [Math]::Abs($c.B - $bg.B)))
      if ($d -le 12) {
        $crop.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
      }
      else {
        $crop.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $c.R, $c.G, $c.B))
      }
    }
  }
  $path = Join-Path $out $row.File
  $crop.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $crop.Dispose()
  Write-Host "wrote $path"
}

$src.Dispose()
