# Repeatedly captures every visible top-level window of a process for a fixed
# duration. Used to catch transient UI states of the real Windows Live Messenger
# client (toasts, flyouts, typing indicators) that disappear before a manual
# capture can be taken.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\watch-window.ps1 -Seconds 60 -IntervalMs 400
#
# Output: assets\reference\watch\<epoch-ms>_<class>_<w>x<h>.png
# assets\ is git-ignored: these captures contain Microsoft artwork and stay local.

param(
  [string]$ProcessName = "msnmsgr",
  [int]$Seconds = 60,
  [int]$IntervalMs = 400,
  [string]$OutDir = (Join-Path $PSScriptRoot "..\assets\reference\watch"),
  [string]$Filter = ""
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

if (-not ("WinWatch" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public static class WinWatch {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public delegate bool EnumProc(IntPtr hwnd, IntPtr param);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr param);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hwnd, StringBuilder s, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hwnd, StringBuilder s, int max);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    public class Win { public IntPtr H; public string C; public string T; public RECT R; }
    public static List<Win> List(uint pid) {
        List<Win> list = new List<Win>();
        EnumWindows(delegate(IntPtr h, IntPtr p) {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            RECT r; if (!GetWindowRect(h, out r)) return true;
            if (r.Right - r.Left < 40 || r.Bottom - r.Top < 30) return true;
            var c = new StringBuilder(256); GetClassNameW(h, c, 256);
            var t = new StringBuilder(512); GetWindowTextW(h, t, 512);
            Win w = new Win(); w.H = h; w.C = c.ToString(); w.T = t.ToString(); w.R = r;
            list.Add(w);
            return true;
        }, IntPtr.Zero);
        return list;
    }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "process '$ProcessName' is not running" }
$pidWanted = [uint32]$proc.Id
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = [IO.Path]::GetFullPath($OutDir)
$manifest = New-Object System.Collections.Generic.List[object]
$deadline = (Get-Date).AddSeconds($Seconds)
$frame = 0

while ((Get-Date) -lt $deadline) {
  $stamp = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  foreach ($w in [WinWatch]::List($pidWanted)) {
    if ($Filter -and ($w.C -notmatch $Filter)) { continue }
    $bw = $w.R.Right - $w.R.Left
    $bh = $w.R.Bottom - $w.R.Top
    $bmp = New-Object System.Drawing.Bitmap $bw, $bh
    $gfx = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $gfx.GetHdc()
    $ok = [WinWatch]::PrintWindow($w.H, $hdc, 2)
    $gfx.ReleaseHdc($hdc)
    if (-not $ok) {
      $hdc = $gfx.GetHdc()
      $ok = [WinWatch]::PrintWindow($w.H, $hdc, 0)
      $gfx.ReleaseHdc($hdc)
    }
    $gfx.Dispose()
    $safe = ($w.C -replace '[^A-Za-z0-9]+', '_')
    $name = "{0}_{1}_{2}x{3}.png" -f $stamp, $safe, $bw, $bh
    $bmp.Save((Join-Path $OutDir $name), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    $manifest.Add([pscustomobject]@{ file = $name; class = $w.C; title = $w.T; width = $bw; height = $bh; left = $w.R.Left; top = $w.R.Top; ms = $stamp })
  }
  $frame++
  Start-Sleep -Milliseconds $IntervalMs
}

$manifest | ConvertTo-Json -Depth 3 | Set-Content (Join-Path $OutDir "watch-$([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()).json") -Encoding utf8
Write-Host "watch complete: $frame frames, $($manifest.Count) captures -> $OutDir"
