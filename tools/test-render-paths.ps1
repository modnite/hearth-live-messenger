# Compares three ways of rasterising the same string, to find which one matches
# the reference placeholder:
#   A) Graphics.FromImage(bitmap)            (what GdiText does today)
#   B) Graphics.FromHdc(bitmap.GetHdc())     (GDI+ onto a device-like surface)
#   C) TextRenderer (plain GDI)              (the Win32 edit control path)
#
# Prints the first ink row of each next to the reference, then the best-match
# mean against the reference crop.
param(
  [string]$Text = "Enter your password",
  [int]$X = 46,
  [int]$Y = 312,
  [int]$W = 120,
  [int]$H = 20,
  [string]$Color = "6D6D6D",
  [string]$Bg = "FFFFFF",
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class CmpKernel
{
    public static int[] InkBounds(Bitmap bmp, int bgR, int bgG, int bgB, int tol)
    {
        BitmapData d = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        int minx = int.MaxValue, miny = int.MaxValue, maxx = -1, maxy = -1;
        try
        {
            byte[] px = new byte[d.Stride * bmp.Height];
            Marshal.Copy(d.Scan0, px, 0, px.Length);
            for (int y = 0; y < bmp.Height; y++)
            {
                int row = y * d.Stride;
                for (int x = 0; x < bmp.Width; x++)
                {
                    int i = row + x * 4;
                    if (Math.Abs(px[i] - bgB) > tol || Math.Abs(px[i + 1] - bgG) > tol || Math.Abs(px[i + 2] - bgR) > tol)
                    {
                        if (x < minx) minx = x;
                        if (x > maxx) maxx = x;
                        if (y < miny) miny = y;
                        if (y > maxy) maxy = y;
                    }
                }
            }
        }
        finally { bmp.UnlockBits(d); }
        return new int[] { minx, miny, maxx, maxy };
    }

    public static double[] Cmp(Bitmap a, Bitmap b, int dx, int dy, int thr)
    {
        BitmapData da = a.LockBits(new Rectangle(0, 0, a.Width, a.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        BitmapData db = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        double sum = 0; long n = 0, over = 0;
        try
        {
            byte[] pa = new byte[da.Stride * a.Height];
            byte[] pb = new byte[db.Stride * b.Height];
            Marshal.Copy(da.Scan0, pa, 0, pa.Length);
            Marshal.Copy(db.Scan0, pb, 0, pb.Length);
            for (int y = 0; y < a.Height; y++)
            {
                int by = y + dy;
                if (by < 0 || by >= b.Height) continue;
                int rowa = y * da.Stride, rowb = by * db.Stride;
                for (int x = 0; x < a.Width; x++)
                {
                    int bx = x + dx;
                    if (bx < 0 || bx >= b.Width) continue;
                    int ia = rowa + x * 4, ib = rowb + bx * 4;
                    int dB = Math.Abs(pa[ia] - pb[ib]);
                    int dG = Math.Abs(pa[ia + 1] - pb[ib + 1]);
                    int dR = Math.Abs(pa[ia + 2] - pb[ib + 2]);
                    int m = Math.Max(dR, Math.Max(dG, dB));
                    sum += m; n++;
                    if (m > thr) over++;
                }
            }
        }
        finally { a.UnlockBits(da); b.UnlockBits(db); }
        return new double[] { n == 0 ? 0 : sum / n, over };
    }
}
"@

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$refCrop = $refBmp.Clone((New-Object System.Drawing.Rectangle $X, $Y, $W, $H),
                         [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)

$bgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Bg)
$fgc = [System.Drawing.ColorTranslator]::FromHtml("#" + $Color)
$pxSize = 10.667
$ptSize = [single]($pxSize * 0.75)

# Renders into a bitmap of the region size with the ink at (inkX, inkY).
function Place($src, $inkX, $inkY, $bgc) {
  $ib = [CmpKernel]::InkBounds($src, $bgc.B, $bgc.G, $bgc.R, 6)
  $canvas = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($canvas)
  $g.Clear($bgc)
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
  $g.DrawImage($src,
    (New-Object System.Drawing.Rectangle ($inkX - $ib[0]), ($inkY - $ib[1]), $src.Width, $src.Height),
    (New-Object System.Drawing.Rectangle 0, 0, $src.Width, $src.Height),
    [System.Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()
  return $canvas
}

function BestShift($crop, $cand) {
  $best = $null
  foreach ($dy in -2..2) {
    foreach ($dx in -2..2) {
      $r = [CmpKernel]::Cmp($crop, $cand, $dx, $dy, 8)
      if ($null -eq $best -or $r[0] -lt $best[0]) { $best = @($r[0], $r[1], $dx, $dy) }
    }
  }
  return $best
}

$variants = @()

# A: Graphics.FromImage
$bmpA = New-Object System.Drawing.Bitmap 400, 60
$gA = [System.Drawing.Graphics]::FromImage($bmpA)
$gA.Clear($bgc)
$gA.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
$gA.TextContrast = 2
$fA = New-Object System.Drawing.Font("Segoe UI", $ptSize)
$brA = New-Object System.Drawing.SolidBrush $fgc
$gA.DrawString($Text, $fA, $brA, [single]10, [single]10, [System.Drawing.StringFormat]::GenericTypographic)
$gA.Dispose()
$variants += [pscustomobject]@{ Name = "FromImage"; Bmp = (Place $bmpA 2 4 $bgc) }

# B: Graphics.FromHdc (device-like surface)
$bmpB = New-Object System.Drawing.Bitmap 400, 60
$gHolder = [System.Drawing.Graphics]::FromImage($bmpB)
$hdc = $gHolder.GetHdc()
$gB = [System.Drawing.Graphics]::FromHdc($hdc)
$gB.Clear($bgc)
$gB.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::ClearTypeGridFit
$gB.TextContrast = 2
$fB = New-Object System.Drawing.Font("Segoe UI", $ptSize)
$brB = New-Object System.Drawing.SolidBrush $fgc
$gB.DrawString($Text, $fB, $brB, [single]10, [single]10, [System.Drawing.StringFormat]::GenericTypographic)
$gB.Dispose()
$gHolder.ReleaseHdc($hdc); $gHolder.Dispose()
$variants += [pscustomobject]@{ Name = "FromHdc"; Bmp = (Place $bmpB 2 4 $bgc) }

# C: GDI via TextRenderer
$bmpC = New-Object System.Drawing.Bitmap 400, 60
$gC = [System.Drawing.Graphics]::FromImage($bmpC)
$gC.Clear($bgc)
$fC = New-Object System.Drawing.Font("Segoe UI", $ptSize)
[System.Windows.Forms.TextRenderer]::DrawText($gC, $Text, $fC, (New-Object System.Drawing.Point 10, 10), $fgc, [System.Windows.Forms.TextFormatFlags]::NoPadding)
$gC.Dispose()
$variants += [pscustomobject]@{ Name = "GdiTextRenderer"; Bmp = (Place $bmpC 2 4 $bgc) }

foreach ($v in $variants) {
  $name = $v.Name
  $cand = $v.Bmp
  $b = BestShift $refCrop $cand
  $ib = [CmpKernel]::InkBounds($cand, $bgc.B, $bgc.G, $bgc.R, 6)
  "=== {0}: ink {1}x{2}  best mean={3:N2} over={4} at ({5},{6})" -f `
    $name, ($ib[2] - $ib[0] + 1), ($ib[3] - $ib[1] + 1), $b[0], $b[1], $b[2], $b[3]
  $row = $ib[1]
  "  row {0}: {1}" -f $row, ((0..14 | ForEach-Object { $c = $cand.GetPixel($_ + $ib[0], $row); "{0:X2}{1:X2}{2:X2}" -f $c.R, $c.G, $c.B }) -join ' ')
  $cand.Dispose()
}

"  ref      : {0}" -f ((0..14 | ForEach-Object { $c = $refBmp.GetPixel($_ + 48, 316); "{0:X2}{1:X2}{2:X2}" -f $c.R, $c.G, $c.B }) -join ' ')

$bmpA.Dispose(); $bmpB.Dispose(); $bmpC.Dispose()
$refCrop.Dispose(); $refBmp.Dispose()
