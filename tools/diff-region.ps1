# Pixel diff inside one rectangle of two 310x700 client captures (window coords).
# Use for chrome plates where the content is identical between the two builds.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\diff-region.ps1 `
#          -Ref ref.png -Ours ours.png -X0 12 -Y0 39 -X1 83 -Y1 104

param(
  [Parameter(Mandatory = $true)][string]$Ref,
  [Parameter(Mandatory = $true)][string]$Ours,
  [Parameter(Mandatory = $true)][int]$X0,
  [Parameter(Mandatory = $true)][int]$Y0,
  [Parameter(Mandatory = $true)][int]$X1,
  [Parameter(Mandatory = $true)][int]$Y1
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$a = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref))
$b = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours))

$sum = 0; $max = 0; $same = 0; $over = 0; $n = 0
for ($y = $Y0; $y -lt $Y1; $y++) {
  for ($x = $X0; $x -lt $X1; $x++) {
    $p = $a.GetPixel($x, $y)
    $q = $b.GetPixel($x, $y)
    $d = [Math]::Max([Math]::Abs($p.R - $q.R), [Math]::Max([Math]::Abs($p.G - $q.G), [Math]::Abs($p.B - $q.B)))
    $sum += $d; $n++
    if ($d -gt $max) { $max = $d }
    if ($d -eq 0) { $same++ }
    if ($d -gt 8) { $over++ }
  }
}
$a.Dispose(); $b.Dispose()

Write-Host ("region ({0},{1})-({2},{3})  {4} px" -f $X0, $Y0, $X1, $Y1, $n)
Write-Host ("mean {0}  max {1}  identical {2} ({3:P1})  >8 {4} ({5:P2})" -f `
    [Math]::Round($sum / $n, 2), $max, $same, ($same / $n), $over, ($over / $n))
