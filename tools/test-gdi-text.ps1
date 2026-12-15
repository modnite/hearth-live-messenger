# The signed-out edit controls are Win32 EDIT fields, so their placeholder text is
# rasterised by GDI, not GDI+. This test draws the string with GDI (TextRenderer,
# the managed wrapper for DrawText) into a crop the size of the reference region and
# sweeps sub-pixel-free origins, sizes and flags to see whether GDI reproduces the
# reference's ClearType fringe phase exactly.
param(
  [string]$Text = "Enter your password",
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png",
  [int]$X = 46,
  [int]$Y = 312,
  [int]$W = 120,
  [int]$H = 20
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -ReferencedAssemblies System.Drawing, System.Windows.Forms -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Windows.Forms;

public static class GdiTextTest
{
    public static Bitmap Render(string text, float pixelSize, Color fg, int drawX, int drawY, string flags)
    {
        Bitmap bmp = new Bitmap(240, 40);
        using (Graphics g = Graphics.FromImage(bmp))
        {
            g.Clear(Color.White);
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.SystemDefault;
            using (Font font = new Font("Segoe UI", pixelSize, FontStyle.Regular, GraphicsUnit.Pixel))
            {
                TextFormatFlags f = TextFormatFlags.NoPrefix;
                foreach (string part in flags.Split('|'))
                {
                    if (part == "NoPadding") f |= TextFormatFlags.NoPadding;
                    if (part == "Left") f |= TextFormatFlags.Left;
                    if (part == "Top") f |= TextFormatFlags.Top;
                    if (part == "PreserveGraphicsClipping") f |= TextFormatFlags.PreserveGraphicsClipping;
                }
                TextRenderer.DrawText(g, text, font, new Rectangle(drawX, drawY, 200, 24), fg, f);
            }
        }
        return bmp;
    }

    public static int[] InkBounds(Bitmap bmp, Color bg, int tol)
    {
        BitmapData d = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        int minx = int.MaxValue, miny = int.MaxValue, maxx = -1, maxy = -1;
        try
        {
            byte[] px = new byte[d.Stride * bmp.Height];
            System.Runtime.InteropServices.Marshal.Copy(d.Scan0, px, 0, px.Length);
            for (int y = 0; y < bmp.Height; y++)
            {
                int row = y * d.Stride;
                for (int x = 0; x < bmp.Width; x++)
                {
                    int i = row + x * 4;
                    if (Math.Abs(px[i] - bg.B) > tol || Math.Abs(px[i + 1] - bg.G) > tol || Math.Abs(px[i + 2] - bg.R) > tol)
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
            System.Runtime.InteropServices.Marshal.Copy(da.Scan0, pa, 0, pa.Length);
            System.Runtime.InteropServices.Marshal.Copy(db.Scan0, pb, 0, pb.Length);
            for (int y = 0; y < a.Height; y++)
            {
                int by = y + dy;
                if (by < 0 || by >= b.Height) continue;
                int ra = y * da.Stride, rb = by * db.Stride;
                for (int x = 0; x < a.Width; x++)
                {
                    int bx = x + dx;
                    if (bx < 0 || bx >= b.Width) continue;
                    int ia = ra + x * 4, ib = rb + bx * 4;
                    int m = Math.Max(Math.Abs(pa[ia] - pb[ib]),
                            Math.Max(Math.Abs(pa[ia + 1] - pb[ib + 1]), Math.Abs(pa[ia + 2] - pb[ib + 2])));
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

$fg = [System.Drawing.ColorTranslator]::FromHtml("#6D6D6D")
$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$refCrop = $refBmp.Clone((New-Object System.Drawing.Rectangle $X, $Y, $W, $H),
                         [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)

# Blit a rendered bitmap into a crop the size of the reference region, with its ink
# box at (ikx, iky), so it can be compared like for like.
function Place($src, $ikx, $iky) {
  $ib = [GdiTextTest]::InkBounds($src, [System.Drawing.Color]::White, 6)
  $canvas = New-Object System.Drawing.Bitmap $W, $H
  $g = [System.Drawing.Graphics]::FromImage($canvas)
  $g.Clear([System.Drawing.Color]::White)
  $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
  $g.DrawImage($src,
    (New-Object System.Drawing.Rectangle ($ikx - $ib[0]), ($iky - $ib[1]), $src.Width, $src.Height),
    (New-Object System.Drawing.Rectangle 0, 0, $src.Width, $src.Height),
    [System.Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()
  return $canvas
}

$results = @()
foreach ($size in 10.667, 11, 10.5, 12) {
  foreach ($flags in "NoPadding|Left|Top", "Left|Top") {
    foreach ($ox in 0, 1) {
      $bmp = [GdiTextTest]::Render($Text, [single]$size, $fg, $ox, 4, $flags)
      $ib = [GdiTextTest]::InkBounds($bmp, [System.Drawing.Color]::White, 6)
      $w = $ib[2] - $ib[0] + 1
      $h = $ib[3] - $ib[1] + 1
      # Put the ink so it starts at x=47,y=0 in the crop and let the shift search align it.
      $cand = Place $bmp 2 4
      $best = $null
      foreach ($dy in -2..2) {
        foreach ($dx in -2..2) {
          $r = [GdiTextTest]::Cmp($refCrop, $cand, $dx, $dy, 8)
          if ($null -eq $best -or $r[0] -lt $best[0]) { $best = @($r[0], $r[1], $dx, $dy) }
        }
      }
      $results += [pscustomobject]@{
        Size = $size; Flags = $flags; Ink = "$w x $h"; Mean = [Math]::Round($best[0], 2)
        Over = $best[1]; Dx = $best[2]; Dy = $best[3]
      }
      $cand.Dispose(); $bmp.Dispose()
    }
  }
}

$results | Sort-Object Mean | Format-Table -AutoSize
$refCrop.Dispose(); $refBmp.Dispose()
