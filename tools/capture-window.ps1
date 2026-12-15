# Captures every visible top-level window of a process to PNG, with its class name and rect.
# Used to measure the real Windows Live Messenger UI on this machine (UI/UX parity work).
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\capture-window.ps1 -ProcessName msnmsgr -Launch
#
# Output: assets\reference\<index>_<class>_<w>x<h>.png plus a windows.json manifest.
# assets\ is git-ignored: these captures contain Microsoft artwork and stay local.

param(
  [string]$ProcessName = "msnmsgr",
  [string]$OutDir = (Join-Path $PSScriptRoot "..\assets\reference"),
  [string]$Label = "",
  [switch]$Launch,
  [int]$WaitSeconds = 5
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

if (-not ("WinCap" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class WinCap {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public delegate bool EnumProc(IntPtr hwnd, IntPtr param);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr param);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hwnd, StringBuilder s, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hwnd, StringBuilder s, int max);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);

    public static string Title(IntPtr hwnd) { var sb = new StringBuilder(512); GetWindowTextW(hwnd, sb, 512); return sb.ToString(); }
    public static string ClassName(IntPtr hwnd) { var sb = new StringBuilder(256); GetClassNameW(hwnd, sb, 256); return sb.ToString(); }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) {
  if (-not $Launch) { throw "process '$ProcessName' is not running (pass -Launch to start it)" }

  $exe = "C:\Program Files (x86)\Windows Live\Messenger\msnmsgr.exe"
  if (-not (Test-Path $exe)) { throw "msnmsgr.exe not found" }
  Write-Host "launching $exe"
  Start-Process $exe
  Start-Sleep -Seconds $WaitSeconds
  $proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $proc) { throw "process did not start" }
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$OutDir = [IO.Path]::GetFullPath($OutDir)
$pidWanted = [uint32]$proc.Id
$windows = New-Object System.Collections.Generic.List[object]
$index = 0

$callback = [WinCap+EnumProc]{
  param($hwnd, $param)

  $owner = [uint32]0
  [void][WinCap]::GetWindowThreadProcessId($hwnd, [ref]$owner)
  if ($owner -ne $pidWanted) { return $true }
  if (-not [WinCap]::IsWindowVisible($hwnd)) { return $true }

  $rect = New-Object WinCap+RECT
  if (-not [WinCap]::GetWindowRect($hwnd, [ref]$rect)) { return $true }
  $w = $rect.Right - $rect.Left
  $h = $rect.Bottom - $rect.Top
  if ($w -lt 40 -or $h -lt 40) { return $true }

  $class = [WinCap]::ClassName($hwnd)
  $title = [WinCap]::Title($hwnd)

  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $gfx = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $gfx.GetHdc()
  # 2 = PW_RENDERFULLCONTENT (works with layered/WPF-era chrome), fall back to 0.
  $ok = [WinCap]::PrintWindow($hwnd, $hdc, 2)
  $gfx.ReleaseHdc($hdc)
  if (-not $ok) {
    $hdc = $gfx.GetHdc()
    $ok = [WinCap]::PrintWindow($hwnd, $hdc, 0)
    $gfx.ReleaseHdc($hdc)
  }
  $gfx.Dispose()

  $script:index++
  $safeClass = ($class -replace '[^A-Za-z0-9]+', '_')
  $prefix = if ($Label) { $Label } else { "{0:D2}" -f $script:index }
  $name = "{0}_{1}_{2}x{3}.png" -f $prefix, $safeClass, $w, $h
  $path = Join-Path $OutDir $name
  # Two windows of the same class and size (two conversations) must not overwrite.
  $seq = 1
  while (Test-Path $path) {
    $name = "{0}_{1}_{2}x{3}_{4}.png" -f $prefix, $safeClass, $w, $h, $seq
    $path = Join-Path $OutDir $name
    $seq++
  }
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()

  $script:windows.Add([pscustomobject]@{
    file   = $name
    class  = $class
    title  = $title
    width  = $w
    height = $h
    left   = $rect.Left
    top    = $rect.Top
    printed = $ok
  })
  Write-Host ("captured {0}  {1}  '{2}'  {3}x{4}" -f $name, $class, $title, $w, $h)
  return $true
}

[void][WinCap]::EnumWindows($callback, [IntPtr]::Zero)

if ($index -eq 0) { Write-Host "no visible windows captured" }
$manifest = if ($Label) { "windows-$Label.json" } else { "windows.json" }
$windows | ConvertTo-Json -Depth 4 | Set-Content (Join-Path $OutDir $manifest) -Encoding utf8
Write-Host "windows: $index -> $OutDir ($manifest)"
