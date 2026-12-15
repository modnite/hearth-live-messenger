# Cuts the static frame art (card, sign-in button, field rings) out of the
# reference capture at 1:1. These frames are bitmap skin art in the real client:
# the button face is banded and the corners are soft, so a WPF Border cannot
# reproduce them pixel for pixel.
#
# Frames keep their interior transparent so live controls and text show through.
# The card and field interiors are white in the app (the plate is white there).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-skins.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\01_MSBLWindowClass_310x700.png"),
  [string]$OutDir    = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

# Inset = how many pixels from each edge are opaque. Everything inside is cleared
# to fully transparent (RGBA 0,0,0,0) so the frame composites over the app's white.
# Blank = a local rect filled with the face colour of its own row (sampled at
# SampleX), used to remove the baked "Sign in" label from the button face; the
# label itself stays live text drawn above the skin.
$skins = @(
  @{ Name = "card.png"; X = 37; Y = 269; W = 236; H = 210; Inset = 2 }
  @{ Name = "field-username.png"; X = 43; Y = 275; W = 224; H = 24; Inset = 2 }
  @{ Name = "field-password.png"; X = 43; Y = 309; W = 224; H = 24; Inset = 2 }
  @{ Name = "button-signin.png"; X = 119; Y = 497; W = 72; H = 23; Inset = 0
     Blank = @(13, 4, 58, 21); SampleX = 6 }
)

foreach ($s in $skins) {
  $bmp = New-Object System.Drawing.Bitmap $s.W, $s.H, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $gr = [System.Drawing.Graphics]::FromImage($bmp)
  $gr.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
  $gr.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $s.W, $s.H),
                (New-Object System.Drawing.Rectangle $s.X, $s.Y, $s.W, $s.H), 'Pixel')
  $gr.Dispose()

  if ($s.Inset -gt 0) {
    $x0 = $s.Inset; $y0 = $s.Inset
    $x1 = $s.W - $s.Inset - 1; $y1 = $s.H - $s.Inset - 1
    for ($py = $y0; $py -le $y1; $py++) {
      for ($px = $x0; $px -le $x1; $px++) {
        $bmp.SetPixel($px, $py, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
      }
    }
  }

  if ($s.Blank) {
    $bx0 = $s.Blank[0]; $by0 = $s.Blank[1]; $bx1 = $s.Blank[2]; $by1 = $s.Blank[3]
    for ($py = $by0; $py -le $by1; $py++) {
      $c = $bmp.GetPixel($s.SampleX, $py)
      for ($px = $bx0; $px -le $bx1; $px++) {
        $bmp.SetPixel($px, $py, $c)
      }
    }
  }

  $path = Join-Path $out $s.Name
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Host "wrote $path"
}

$src.Dispose()
