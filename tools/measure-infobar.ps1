# Bounding box of the yellow info bar in a reference capture.
param([string]$Source = "assets\reference\signed-in\01_MSBLWindowClass_310x700.png")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$minx = 9999; $miny = 9999; $maxx = -1; $maxy = -1
for ($y = 120; $y -lt 220; $y++) {
  for ($x = 0; $x -lt 310; $x++) {
    $c = $img.GetPixel($x, $y)
    if ($c.R -gt 245 -and $c.G -gt 240 -and $c.B -lt 232 -and $c.B -gt 140) {
      if ($x -lt $minx) { $minx = $x }
      if ($x -gt $maxx) { $maxx = $x }
      if ($y -lt $miny) { $miny = $y }
      if ($y -gt $maxy) { $maxy = $y }
    }
  }
}
$img.Dispose()
Write-Host ("bar ({0},{1})-({2},{3})  w={4} h={5}" -f $minx, $miny, $maxx, $maxy, ($maxx - $minx + 1), ($maxy - $miny + 1))
