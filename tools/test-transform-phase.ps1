# GDI+ snaps a DrawString origin given in device pixels to whole pixels, but a
# fractional world transform is applied in device space *after* layout, so it can
# shift the glyph raster by a sub-pixel amount. That would reproduce the reference
# placeholder's ClearType fringe phase while keeping real, live text.
#
# Renders the same string under several TranslateTransform phases, reports whether
# the rasters differ, and the best match against the reference crop.
param(
  [string]$Text = "Enter your password",
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png",
  [int]$RefX = 46,
  [int]$RefY = 312,
  [int]$RefW = 120,
  [int]$RefH = 20,
  [int]$InkX = 2,
  [int]$InkY = 4,
  [double]$Size = 10.667,
  [double]$BaseX = 52,
  [double]$BaseY = 316
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Text;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;

public static class PhaseText
{
    public static Bitmap Render(string text, double sizePx, Color fg, Color bg, float phase, int w, int h)
    {
        Bitmap bmp = new Bitmap(w, h);
        using (Graphics g = Graphics.FromImage(bmp))
        {
            g.Clear(bg);
            g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
            g.TextContrast = 2;
            g.PixelOffsetMode = PixelOffsetMode.Half;
            using (Font font = new Font("Segoe UI", (float)(sizePx * 0.75), FontStyle.Regular, GraphicsUnit.Point))
            using (SolidBrush brush = new SolidBrush(fg))
            {
                if (phase != 0f) g.TranslateTransform(phase, 0f);
                g.DrawString(text, font, brush, 20f, 20f, StringFormat.GenericTypographic);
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

$bg = [System.Drawing.Color]::White
$fg = [System.Drawing.ColorTranslator]::FromHtml("#6D6D6D")

$refBmp = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Ref).Path)
$refCrop = $refBmp.Clone((New-Object System.Drawing.Rectangle $RefX, $RefY, $RefW, $RefH),
                         [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)

function Place($src, $inkX, $inkY, $bg) {
  $ib = [PhaseText]::InkBounds($src, $bg, 6)
  $canvas = New-Object System.Drawing.Bitmap $RefW, $RefH
  $g = [System.Drawing.Graphics]::FromImage($canvas)
  $g.Clear($bg)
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
  foreach ($dy in -1..1) {
    foreach ($dx in -1..1) {
      $r = [PhaseText]::Cmp($crop, $cand, $dx, $dy, 8)
      if ($null -eq $best -or $r[0] -lt $best[0]) { $best = @($r[0], $r[1], $dx, $dy) }
    }
  }
  return $best
}

$base = $null
foreach ($ph in 0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875,
               -0.125, -0.25, -0.375, -0.5) {
  $bmp = [PhaseText]::Render($Text, $Size, $fg, $bg, [single]$ph, 640, 90)
  $cand = Place $bmp $InkX $InkY $bg
  $diff = -1
  if ($null -eq $base) { $base = $cand.Clone() }
  else {
    $diff = 0
    for ($y = 0; $y -lt $RefH; $y++) {
      for ($x = 0; $x -lt $RefW; $x++) {
        if ($base.GetPixel($x, $y).ToArgb() -ne $cand.GetPixel($x, $y).ToArgb()) { $diff++ }
      }
    }
  }
  $b = BestShift $refCrop $cand
  $ib = [PhaseText]::InkBounds($cand, $bg, 6)
  "phase {0,6}: diffFrom0={1,4} ink {2}x{3} mean={4:N2} over={5} at ({6},{7})" -f `
    $ph, $diff, ($ib[2] - $ib[0] + 1), ($ib[3] - $ib[1] + 1), $b[0], $b[1], $b[2], $b[3]
  $cand.Dispose(); $bmp.Dispose()
}

$refCrop.Dispose(); $refBmp.Dispose()
