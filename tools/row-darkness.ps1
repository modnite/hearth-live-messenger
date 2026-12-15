# Reports, for each row in a band, how many dark pixels it contains — used to
# find text rows on a light background.
# Usage: powershell -ExecutionPolicy Bypass -File tools\row-darkness.ps1 -Source <png> -X0 84 -X1 260 -Y0 30 -Y1 120

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$Y1,
  [int]$Threshold = 110
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
for ($y = $Y0; $y -lt $Y1; $y++) {
  $dark = 0
  for ($x = $X0; $x -lt $X1; $x++) {
    $c = $img.GetPixel($x, $y)
    if ($c.R -lt $Threshold -and $c.G -lt $Threshold -and $c.B -lt $Threshold) { $dark++ }
  }
  if ($dark -gt 0) { Write-Host ("y={0}  dark={1}" -f $y, $dark) }
}
$img.Dispose()
