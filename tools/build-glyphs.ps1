# Cuts small skin glyphs out of reference captures into app-ready PNGs.
# Glyphs are cropped 1:1 including their baked drop shadow, so they must be
# drawn over the same background colour they were captured on.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-glyphs.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\01_MSBLWindowClass_310x700.png"),
  [string]$OutDir    = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

# The "Available" status tile in the Sign in as row: 10x8 gloss with a 2 px shadow.
# The unchecked checkbox face: 1 px #A9A9A9 border, 1 px #F0F0F0 inner ring and a
# soft radial gloss that is not worth re-deriving as a vector gradient.
#
# The two field placeholders are Win32 EDIT text. Their ClearType fringes are at a
# sub-pixel phase that neither GDI+ (DrawString snaps the run origin) nor GDI
# reproduces, so the rasters are cut 1:1 over their (white) field background.
# They are static strings and only ever shown while the field is empty.
$glyphs = @(
  @{ Name = "badge-online.png"; X = 103; Y = 348; W = 14; H = 14 }
  @{ Name = "checkbox-unchecked.png"; X = 46; Y = 379; W = 13; H = 13 }
  @{ Name = "placeholder-username.png"; X = 49; Y = 281; W = 132; H = 12 }
  @{ Name = "placeholder-password.png"; X = 48; Y = 315; W = 101; H = 12 }
)

foreach ($g in $glyphs) {
  $bmp = New-Object System.Drawing.Bitmap $g.W, $g.H
  $gr = [System.Drawing.Graphics]::FromImage($bmp)
  $gr.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $g.W, $g.H),
                (New-Object System.Drawing.Rectangle $g.X, $g.Y, $g.W, $g.H), 'Pixel')
  $gr.Dispose()
  $path = Join-Path $out $g.Name
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "wrote $path"
}

$src.Dispose()
