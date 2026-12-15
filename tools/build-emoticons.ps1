# Cuts the pinned emoticons out of the picker capture. Finds each icon by
# colourfulness (colour spread over white/grey frame) so no grid guessing is
# needed, then saves one PNG per icon plus a contact sheet.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\build-emoticons.ps1

param(
  [string]$Reference = (Join-Path $PSScriptRoot "..\assets\reference\states\emoticon-picker_377x246.png"),
  [string]$OutDir = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\emoticons"),
  [int]$Y0 = 118
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$src = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Reference))
$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

function Colourful([System.Drawing.Color]$c) {
  # Anything clearly not white / light grey frame or text.
  $max = [Math]::Max($c.R, [Math]::Max($c.G, $c.B))
  $min = [Math]::Min($c.R, [Math]::Min($c.G, $c.B))
  return ($max - $min) -gt 40 -or $max -lt 150
}

$icons = @()
$y = $Y0
while ($y -lt $src.Height - 8) {
  # Row extent: scan for any colourful pixel in this band.
  $rowHit = $false
  for ($yy = $y; $yy -lt [Math]::Min($y + 26, $src.Height); $yy++) {
    for ($xx = 4; $xx -lt $src.Width - 4; $xx++) {
      if (Colourful $src.GetPixel($xx, $yy)) { $rowHit = $true; break }
    }
    if ($rowHit) { break }
  }
  if (-not $rowHit) { $y += 4; continue }

  # Collect icon boxes in this row: consecutive colourful columns.
  $cols = @()
  for ($xx = 4; $xx -lt $src.Width - 4; $xx++) {
    $hit = $false
    for ($yy = $y; $yy -lt [Math]::Min($y + 26, $src.Height); $yy++) {
      if (Colourful $src.GetPixel($xx, $yy)) { $hit = $true; break }
    }
    $cols += $hit
  }

  $start = -1
  for ($i = 0; $i -le $cols.Count; $i++) {
    $hit = ($i -lt $cols.Count) -and $cols[$i]
    if ($hit -and $start -lt 0) { $start = $i }
    if (-not $hit -and $start -ge 0) {
      $x0 = $start + 4; $x1 = $i - 1 + 4
      if (($x1 - $x0) -ge 6) {
        # Vertical extent within this column run.
        $ty = $y; $by = $y
        for ($yy = $y; $yy -lt [Math]::Min($y + 26, $src.Height); $yy++) {
          $any = $false
          for ($xx = $x0; $xx -le $x1; $xx++) { if (Colourful $src.GetPixel($xx, $yy)) { $any = $true; break } }
          if ($any) { if ($ty -eq $y) { $ty = $yy }; $by = $yy }
        }
        $w = $x1 - $x0 + 1; $h = $by - $ty + 1
        if ($w -ge 8 -and $h -ge 8 -and $w -le 26 -and $h -le 26) {
          $bmp = New-Object System.Drawing.Bitmap $w, $h
          $g = [System.Drawing.Graphics]::FromImage($bmp)
          $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle $x0, $ty, $w, $h), 'Pixel')
          $g.Dispose()
          $icons += ,$bmp
        }
      }
      $start = -1
    }
  }
  $y += 26
}

for ($i = 0; $i -lt $icons.Count; $i++) {
  $icons[$i].Save((Join-Path $out ("emo-{0:00}.png" -f ($i + 1))), [System.Drawing.Imaging.ImageFormat]::Png)
}

# Contact sheet at 2x with indices.
$cell = 34
$colsCount = 12
$rows = [Math]::Ceiling($icons.Count / $colsCount)
$sheet = New-Object System.Drawing.Bitmap ($colsCount * $cell), ([Math]::Max(1, $rows) * $cell)
$sg = [System.Drawing.Graphics]::FromImage($sheet)
$sg.Clear([System.Drawing.Color]::White)
$font = New-Object System.Drawing.Font("Segoe UI", 6)
for ($i = 0; $i -lt $icons.Count; $i++) {
  $cx = ($i % $colsCount) * $cell + 4
  $cy = [Math]::Floor($i / $colsCount) * $cell + 4
  $sg.DrawImageUnscaled($icons[$i], $cx, $cy)
  $sg.DrawString(("{0:00}" -f ($i + 1)), $font, [System.Drawing.Brushes]::Black, $cx, $cy + 22)
}
$sg.Dispose()
$sheetPath = Join-Path $out "contact-sheet.png"
$sheet.Save($sheetPath, [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()

foreach ($icon in $icons) { $icon.Dispose() }
$src.Dispose()
Write-Host ("wrote {0} emoticons + {1}" -f $icons.Count, $sheetPath)
