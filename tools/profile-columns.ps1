# Prints the colour at every row along a few columns so band boundaries can be
# read off a reference capture (contact list chrome).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\profile-columns.ps1 -Source <png>

param(
  [Parameter(Mandatory = $true)][string]$Source,
  [string]$Columns = "5,150,300",
  [int]$Step = 1
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Source))
$cols = @($Columns.Split(",") | ForEach-Object { [int]$_ })
$last = @{}
foreach ($c in $cols) { $last[$c] = $null }

for ($y = 0; $y -lt $img.Height; $y += $Step) {
  $line = "{0,4}:" -f $y
  foreach ($c in $cols) {
    $p = $img.GetPixel($c, $y)
    $hex = "{0:X2}{1:X2}{2:X2}" -f $p.R, $p.G, $p.B
    $line += "  x$c=$hex"
    if ($last[$c] -eq $null) { $last[$c] = $hex }
    elseif ($last[$c] -ne $hex) {
      $line += "*"
      $last[$c] = $hex
    }
  }
  Write-Output $line
}

$img.Dispose()
