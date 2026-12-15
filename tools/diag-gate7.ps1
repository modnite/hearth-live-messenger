# Diagnostics for the sign-in capture: caret geometry, button face colours,
# placeholder rasterisation equivalence and sub-region ink positions.
param(
  [Parameter(Mandatory = $true)][string]$Ours,
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$a = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$b = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ours).Path)

function Hex($c) { "#{0:X2}{1:X2}{2:X2}" -f $c.R, $c.G, $c.B }

function InkBox($bmp, $x0, $y0, $x1, $y1, $thr) {
  $minx = 9999; $maxx = -1; $miny = 9999; $maxy = -1
  for ($y = $y0; $y -le $y1; $y++) {
    for ($x = $x0; $x -le $x1; $x++) {
      $c = $bmp.GetPixel($x, $y)
      $l = 0.299 * $c.R + 0.587 * $c.G + 0.114 * $c.B
      if ($l -lt $thr) {
        if ($x -lt $minx) { $minx = $x }
        if ($x -gt $maxx) { $maxx = $x }
        if ($y -lt $miny) { $miny = $y }
        if ($y -gt $maxy) { $maxy = $y }
      }
    }
  }
  if ($maxx -lt 0) { return $null }
  return @($minx, $miny, $maxx, $maxy)
}

function Show($name, $bb) {
  if ($null -eq $bb) { "{0,-14} none" -f $name; return }
  "{0,-14} win {1},{2}..{3},{4}  w={5} h={6}  client {7},{8}" -f `
    $name, $bb[0], $bb[1], $bb[2], $bb[3], ($bb[2] - $bb[0] + 1), ($bb[3] - $bb[1] + 1), ($bb[0] - 8), ($bb[1] - 31)
}

"=== reference caret (username field) ==="
for ($y = 277; $y -le 295; $y++) {
  $line = ""
  for ($x = 45; $x -le 52; $x++) { $line += ("{0:X2} " -f $a.GetPixel($x, $y).R) }
  "  y=$y g=$line"
}

"=== reference button face colours, x=125 and x=180, y=500..518 ==="
for ($y = 500; $y -le 518; $y++) {
  "  y=$y x125={0} x180={1}" -f (Hex $a.GetPixel(125, $y)), (Hex $a.GetPixel(180, $y))
}

"=== ink boxes (threshold 245) ==="
Show "pwd-ref"  (InkBox $a 44 311 200 331 245)
Show "pwd-ours" (InkBox $b 44 311 200 331 245)
Show "combo-ref"  (InkBox $a 48 276 200 296 245)
Show "combo-ours" (InkBox $b 48 276 200 296 245)
Show "one-ref"   (InkBox $a 28 234 60 252 245)
Show "one-ours"  (InkBox $b 28 234 60 252 245)
Show "signup-ref"  (InkBox $a 60 234 115 252 245)
Show "signup-ours" (InkBox $b 60 234 115 252 245)
Show "priv-ref"  (InkBox $a 10 664 118 682 200)
Show "priv-ours" (InkBox $b 10 664 118 682 200)
Show "srv-ref"   (InkBox $a 128 664 215 682 200)
Show "srv-ours"  (InkBox $b 128 664 215 682 200)
Show "btn-ref"   (InkBox $a 125 500 205 518 120)
Show "btn-ours"  (InkBox $b 125 500 205 518 120)

# Compare a tight ink crop of ref vs ours vs a standalone GDI+ render.
$bgc = [System.Drawing.Color]::White
$gcol = [System.Drawing.Color]::FromArgb(0x6D, 0x6D, 0x6D)

function TightCrop($bmp, $x0, $y0, $x1, $y1, $bg) {
  $minx = 9999; $maxx = -1; $miny = 9999; $maxy = -1
  for ($y = $y0; $y -le $y1; $y++) {
    for ($x = $x0; $x -le $x1; $x++) {
      $c = $bmp.GetPixel($x, $y)
      $d = [Math]::Max([Math]::Abs($c.R - $bg.R), [Math]::Max([Math]::Abs($c.G - $bg.G), [Math]::Abs($c.B - $bg.B)))
      if ($d -gt 6) {
        if ($x -lt $minx) { $minx = $x }
        if ($x -gt $maxx) { $maxx = $x }
        if ($y -lt $miny) { $miny = $y }
        if ($y -gt $maxy) { $maxy = $y }
      }
    }
  }
  return $bmp.Clone((New-Object System.Drawing.Rectangle $minx, $miny, ($maxx - $minx + 1), ($maxy - $miny + 1)),
                    [System.Drawing.Imaging.PixelFormat]::Format32bppRgb)
}

function Render($text, $px) {
  $bmp = New-Object System.Drawing.Bitmap 420, 60
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.Clear($bgc)
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
  $g.TextContrast = 2
  $f = New-Object System.Drawing.Font("Segoe UI", ([single]($px * 0.75)))
  $br = New-Object System.Drawing.SolidBrush $gcol
  $sf = [System.Drawing.StringFormat]::GenericTypographic
  $g.DrawString($text, $f, $br, [single]10, [single]10, $sf)
  $g.Dispose(); $f.Dispose(); $br.Dispose()
  return $bmp
}

function Best($a2, $b2) {
  $w = [Math]::Min($a2.Width, $b2.Width); $h = [Math]::Min($a2.Height, $b2.Height)
  $best = $null
  foreach ($dy in -2..2) {
    foreach ($dx in -2..2) {
      $sum = 0.0; $n = 0; $over = 0
      for ($y = 0; $y -lt $h; $y++) {
        for ($x = 0; $x -lt $w; $x++) {
          $bx = $x + $dx; $by = $y + $dy
          if ($bx -lt 0 -or $by -lt 0 -or $bx -ge $b2.Width -or $by -ge $b2.Height) { continue }
          $ca = $a2.GetPixel($x, $y); $cb = $b2.GetPixel($bx, $by)
          $d = [Math]::Max([Math]::Abs($ca.R - $cb.R), [Math]::Max([Math]::Abs($ca.G - $cb.G), [Math]::Abs($ca.B - $cb.B)))
          $sum += $d; $n++
          if ($d -gt 8) { $over++ }
        }
      }
      if ($n -eq 0) { continue }
      $m = $sum / $n
      if ($null -eq $best -or $m -lt $best[0]) { $best = @($m, $over, $dx, $dy) }
    }
  }
  return $best
}

"=== placeholder rasterisation: ref ink vs ours ink vs fresh render ==="
$pwdRef = TightCrop $a 44 311 200 331 $bgc
$pwdOurs = TightCrop $b 44 311 200 331 $bgc
foreach ($px in 10.667) {
  $r = Render "Enter your password" $px
  $rt = TightCrop $r 0 0 419 59 $bgc
  $cmp1 = Best $pwdRef $rt
  $cmp2 = Best $pwdOurs $rt
  $cmp3 = Best $pwdRef $pwdOurs
  "  px=$px render {0}x{1}" -f $rt.Width, $rt.Height
  "    ref  vs render : mean={0:N2} over={1} at ({2},{3})" -f $cmp1[0], $cmp1[1], $cmp1[2], $cmp1[3]
  "    ours vs render : mean={0:N2} over={1} at ({2},{3})" -f $cmp2[0], $cmp2[1], $cmp2[2], $cmp2[3]
  "    ref  vs ours   : mean={0:N2} over={1} at ({2},{3})  sizes {4}x{5} / {6}x{7}" -f $cmp3[0], $cmp3[1], $cmp3[2], $cmp3[3], $pwdRef.Width, $pwdRef.Height, $pwdOurs.Width, $pwdOurs.Height
  $rt.Dispose(); $r.Dispose()
}

"=== combo placeholder (skipping the caret columns 46..48) ==="
$comboRef = TightCrop $a 49 277 210 298 $bgc
$comboOurs = TightCrop $b 49 277 210 298 $bgc
$r2 = Render "Example555@hotmail.com" 10.667
$rt2 = TightCrop $r2 0 0 419 59 $bgc
"  ref {0}x{1}  ours {2}x{3}  render {4}x{5}" -f $comboRef.Width, $comboRef.Height, $comboOurs.Width, $comboOurs.Height, $rt2.Width, $rt2.Height
foreach ($pxTried in 10.667, 11, 11.25, 11.5) {
  $rr = Render "Example555@hotmail.com" $pxTried
  $rtt = TightCrop $rr 0 0 419 59 $bgc
  $c1 = Best $comboRef $rtt
  "  px={0,-6} render {1}x{2}  ref vs render mean={3:N2} over={4} at ({5},{6})" -f $pxTried, $rtt.Width, $rtt.Height, $c1[0], $c1[1], $c1[2], $c1[3]
  $rtt.Dispose(); $rr.Dispose()
}
$c2 = Best $comboRef $comboOurs
"  ref vs ours mean={0:N2} over={1} at ({2},{3})" -f $c2[0], $c2[1], $c2[2], $c2[3]

$pwdRef.Dispose(); $pwdOurs.Dispose(); $comboRef.Dispose(); $comboOurs.Dispose()
$a.Dispose(); $b.Dispose()
