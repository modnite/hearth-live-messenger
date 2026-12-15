# Finds the GDI+ settings that reproduce a text run in the reference capture.
#
# Renders the string into a canvas at a known ink origin, then compares it with
# the same-size crop of the reference over a small search grid. Comparison runs
# in a compiled kernel so a full sweep finishes in seconds.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\fit-text.ps1 `
#     -Text "Enter your password" -X 46 -Y 312 -W 120 -H 20 `
#     -Color 6D6D6D -Bg FFFFFF -InkX 2 -InkY 4

param(
  [Parameter(Mandatory = $true)][string]$Text,
  [Parameter(Mandatory = $true)][int]$X,
  [Parameter(Mandatory = $true)][int]$Y,
  [Parameter(Mandatory = $true)][int]$W,
  [Parameter(Mandatory = $true)][int]$H,
  [string]$Color = "333333",
  [string]$Family = "Segoe UI",
  [string]$Bg = "FFFFFF",
  # Ink origin inside the region (0,0 = region top-left).
  [int]$InkX = 0,
  [int]$InkY = 0,
  [string]$Sizes = "10.5,10.667,11,11.25",
  [string]$Contrasts = "0,1,2,3,4,5,6",
  [string]$Hints = "ClearTypeGridFit,AntiAliasGridFit",
  [string]$Formats = "Typo,Default",
  [string]$Phases = "0,0.5",
  [int]$Top = 12,
  [string]$Ref = "assets\reference\01_MSBLWindowClass_310x700.png"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class FitKernel
{
    public delegate void PixAction(int x, int y, int r, int g, int b);

    public static int[] InkBounds(Bitmap bmp, int bgR, int bgG, int bgB, int tol)
    {
        Rectangle r = new Rectangle(0, 0, bmp.Width, bmp.Height);
        BitmapData d = bmp.LockBits(r, ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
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
        double sum = 0;
        long n = 0, over = 0;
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
                    sum += m;
                    n++;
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

$results = @()

foreach ($sz in $Sizes.Split(",")) {
  $px = [double]$sz
  foreach ($ct in $Contrasts.Split(",")) {
    foreach ($hintName in $Hints.Split(",")) {
      $hint = [System.Drawing.Text.TextRenderingHint]$hintName
      foreach ($fmtName in $Formats.Split(",")) {
        foreach ($phase in $Phases.Split(",")) {
          $ph = [double]$phase

          # Draw on a roomy canvas so nothing clips.
          $big = New-Object System.Drawing.Bitmap 640, 90
          $g = [System.Drawing.Graphics]::FromImage($big)
          $g.Clear($bgc)
          $g.TextRenderingHint = $hint
          $g.TextContrast = [int]$ct
          $font = New-Object System.Drawing.Font($Family, ([single]($px * 0.75)))
          $brush = New-Object System.Drawing.SolidBrush $fgc
          if ($fmtName -eq "Typo") { $sf = [System.Drawing.StringFormat]::GenericTypographic }
          else { $sf = [System.Drawing.StringFormat]::GenericDefault }
          $g.DrawString($Text, $font, $brush, [single](20 + $ph), [single](20), $sf)
          $g.Dispose(); $font.Dispose(); $brush.Dispose()

          $ib = [FitKernel]::InkBounds($big, $bgc.B, $bgc.G, $bgc.R, 6)
          if ($ib[2] -lt 0) { $big.Dispose(); continue }

          # Paste so the render's ink origin lands on the requested ink point.
          $canvas = New-Object System.Drawing.Bitmap $W, $H
          $g2 = [System.Drawing.Graphics]::FromImage($canvas)
          $g2.Clear($bgc)
          $g2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
          $g2.DrawImage($big,
            (New-Object System.Drawing.Rectangle ($InkX - $ib[0]), ($InkY - $ib[1]), $big.Width, $big.Height),
            (New-Object System.Drawing.Rectangle 0, 0, $big.Width, $big.Height),
            [System.Drawing.GraphicsUnit]::Pixel)
          $g2.Dispose()

          $best = $null
          foreach ($dy in -2..2) {
            foreach ($dx in -2..2) {
              $r = [FitKernel]::Cmp($refCrop, $canvas, $dx, $dy, 8)
              if ($null -eq $best -or $r[0] -lt $best[0]) {
                $best = @($r[0], $r[1], $dx, $dy)
              }
            }
          }

          $results += [pscustomobject]@{
            Family = $Family; Size = $px; Contrast = $ct; Hint = $hintName; Format = $fmtName; Phase = $ph
            Mean = [Math]::Round($best[0], 2); Over = [int]$best[1]; Dx = $best[2]; Dy = $best[3]
          }

          $canvas.Dispose(); $big.Dispose()
        }
      }
    }
  }
}

"region {0},{1} {2}x{3}  text '{4}'  ink target {5},{6}" -f $X, $Y, $W, $H, $Text, $InkX, $InkY
$results | Sort-Object Mean | Select-Object -First $Top | Format-Table -AutoSize

$refCrop.Dispose(); $refBmp.Dispose()
