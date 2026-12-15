# Builds a labelled contact sheet of every 16x16 PNG in assets\png so individual
# glyphs (status badges, section icons, toolbar glyphs) can be identified.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\sheet-16px.ps1

param(
  [string]$Dir = (Join-Path $PSScriptRoot "..\assets\png"),
  [string]$Out = (Join-Path $PSScriptRoot "..\assets\reference\wlm-icons\sheet-16px.png"),
  [int]$Cell = 34,
  [int]$Cols = 12
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$files = Get-ChildItem $Dir -Filter *.png | Sort-Object Name
$rows = New-Object System.Collections.Generic.List[object]

foreach ($file in $files) {
  $bmp = [System.Drawing.Bitmap]::FromFile($file.FullName)
  if ($bmp.Width -eq 16 -and $bmp.Height -eq 16) { $rows.Add([pscustomobject]@{ Name = $file.BaseName; Bitmap = $bmp }) }
  else { $bmp.Dispose() }
}

$lines = [Math]::Ceiling($rows.Count / $Cols)
$width = $Cols * $Cell
$height = [int][Math]::Max(1, $lines * ($Cell + 12))
$sheet = New-Object System.Drawing.Bitmap $width, $height
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.Clear([System.Drawing.Color]::FromArgb(255, 245, 245, 245))
$font = New-Object System.Drawing.Font("Segoe UI", 6)
$brush = [System.Drawing.Brushes]::Black

for ($i = 0; $i -lt $rows.Count; $i++) {
  $col = $i % $Cols
  $row = [Math]::Floor($i / $Cols)
  $x = $col * $Cell + 4
  $y = $row * ($Cell + 12) + 4
  $g.DrawImageUnscaled($rows[$i].Bitmap, $x, $y)
  $g.DrawRectangle([System.Drawing.Pens]::LightGray, $x - 1, $y - 1, 17, 17)
  $label = $rows[$i].Name.Split("_")[0]
  $g.DrawString($label, $font, $brush, $x - 2, $y + 18)
}

$g.Dispose()
New-Item -ItemType Directory -Force -Path (Split-Path $Out) | Out-Null
$sheet.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()
foreach ($r in $rows) { $r.Bitmap.Dispose() }
Write-Host ("wrote {0}  {1} icons, {2} rows" -f $Out, $rows.Count, $lines)
