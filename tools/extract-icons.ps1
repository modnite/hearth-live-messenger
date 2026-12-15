# Extracts the icon resources of the installed Messenger client so the caption
# and tray icon use the same artwork as the reference (read-only on the install).
# Saves every icon index at 16 and 32 px as a PNG, plus a contact sheet, into
# assets\reference\icons (git-ignored). Then builds a two-size .ico for the app.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\extract-icons.ps1

param(
  [string]$Exe = "C:\Program Files (x86)\Windows Live\Messenger\msnmsgr.exe",
  [string]$OutDir = (Join-Path $PSScriptRoot "..\assets\reference\wlm-icons"),
  [string]$AppIcon = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\app.ico"),
  [string]$TrayPng = (Join-Path $PSScriptRoot "..\src\HearthLiveMessenger.App\Assets\tray.png")
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Drawing;
using System.Runtime.InteropServices;

public static class IconExtract
{
    [DllImport("user32.dll", CharSet = CharSet.Auto)]
    static extern uint PrivateExtractIcons(string file, int index, int cx, int cy,
        IntPtr[] icons, uint[] ids, uint count, uint flags);

    public static Bitmap[] Get(string file, int index, int size, out bool found)
    {
        IntPtr[] h = new IntPtr[1];
        uint[] ids = new uint[1];
        uint n = PrivateExtractIcons(file, index, size, size, h, ids, 1, 0);
        found = n == 1 && h[0] != IntPtr.Zero;
        if (!found) return new Bitmap[0];
        using (Icon ic = Icon.FromHandle(h[0]))
        using (Bitmap bmp = ic.ToBitmap())
        {
            Bitmap copy = new Bitmap(bmp.Width, bmp.Height, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(copy)) g.DrawImageUnscaled(bmp, 0, 0);
            DestroyIcon(h[0]);
            return new Bitmap[] { copy };
        }
    }

    [DllImport("user32.dll")]
    static extern bool DestroyIcon(IntPtr h);

    // Writes a Vista+ .ico containing PNG-compressed entries (16 and 32 px).
    public static void WriteIco(string path, Bitmap[] images)
    {
        byte[][] png = new byte[images.Length][];
        for (int i = 0; i < images.Length; i++)
        {
            using (System.IO.MemoryStream ms = new System.IO.MemoryStream())
            {
                images[i].Save(ms, System.Drawing.Imaging.ImageFormat.Png);
                png[i] = ms.ToArray();
            }
        }
        int offset = 6 + 16 * images.Length;
        using (System.IO.BinaryWriter w = new System.IO.BinaryWriter(System.IO.File.Create(path)))
        {
            w.Write((ushort)0); w.Write((ushort)1); w.Write((ushort)images.Length);
            for (int i = 0; i < images.Length; i++)
            {
                w.Write((byte)(images[i].Width >= 256 ? 0 : images[i].Width));
                w.Write((byte)(images[i].Height >= 256 ? 0 : images[i].Height));
                w.Write((byte)0); w.Write((byte)0);          // palette, reserved
                w.Write((ushort)1); w.Write((ushort)32);     // planes, bpp
                w.Write((uint)png[i].Length);
                w.Write((uint)offset);
                offset += png[i].Length;
            }
            for (int i = 0; i < images.Length; i++) w.Write(png[i]);
        }
    }
}
"@

$out = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $out | Out-Null

$sizes = 16, 32
$sheet = $null
$rows = @()
foreach ($size in $sizes) {
  for ($i = 0; $i -lt 12; $i++) {
    $found = $false
    $bmps = [IconExtract]::Get($Exe, $i, $size, [ref]$found)
    if (-not $found) { break }
    $bmp = $bmps[0]
    $file = Join-Path $out ("msnmsgr-{0}-{1}.png" -f $i, $size)
    $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
    Write-Host ("icon {0} @{1}px  {2}x{3} -> {4}" -f $i, $size, $bmp.Width, $bmp.Height, (Split-Path $file -Leaf))
    $rows += [pscustomobject]@{ Index = $i; Size = $size; Bitmap = $bmp }
    if ($size -eq 16 -and $i -eq 0) { $icon16 = $bmp }
    if ($size -eq 32 -and $i -eq 0) { $icon32 = $bmp }
  }
}

# Contact sheet: every icon in its index order, 16px row above 32px row.
$cols = 12
$cell = 40
$sheet = New-Object System.Drawing.Bitmap ($cols * $cell), (2 * $cell)
$g = [System.Drawing.Graphics]::FromImage($sheet)
$g.Clear([System.Drawing.Color]::FromArgb(255, 240, 240, 240))
foreach ($r in $rows) {
  $x = $r.Index * $cell + 4
  if ($r.Size -eq 16) { $y = 4 } else { $y = $cell + 4 }
  $g.DrawImageUnscaled($r.Bitmap, $x, $y)
  $g.DrawRectangle([System.Drawing.Pens]::LightGray, $x - 1, $y - 1, $r.Bitmap.Width + 1, $r.Bitmap.Height + 1)
}
$g.Dispose()
$sheetPath = Join-Path $out "icons-contact-sheet.png"
$sheet.Save($sheetPath, [System.Drawing.Imaging.ImageFormat]::Png)
$sheet.Dispose()

if ($icon16) {
  $icon16.Save([IO.Path]::GetFullPath($TrayPng), [System.Drawing.Imaging.ImageFormat]::Png)
  Write-Host "wrote $TrayPng"
}
if ($icon16 -and $icon32) {
  [IconExtract]::WriteIco([IO.Path]::GetFullPath($AppIcon), @($icon16, $icon32))
  Write-Host "wrote $AppIcon"
}

foreach ($r in $rows) { $r.Bitmap.Dispose() }
