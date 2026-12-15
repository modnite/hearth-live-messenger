# Clicks a point inside a window (coordinates relative to the window's top-left corner)
# and optionally captures the result. Built for driving the real Windows Live Messenger
# client, whose DirectUI surface exposes no UI Automation children.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\click-window.ps1 -X 281 -Y 64 -Label status-menu
#
# Coordinates are always window-relative so they survive the window being moved.

param(
  [int]$X = 0,
  [int]$Y = 0,
  [string]$ProcessName = "msnmsgr",
  [string]$Label = "",
  [int]$SettleMs = 900,
  [switch]$NoCapture,
  [switch]$RightClick,
  [switch]$DoubleClick,
  [int]$AbsX = -2147483648,
  [int]$AbsY = -2147483648,
  [string]$Class = "MSBLWindowClass",
  [string]$TitleMatch = ""
)

$ErrorActionPreference = "Stop"

if (-not ("WlmClick" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WlmClick {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, IntPtr extra);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr param);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr hwnd, System.Text.StringBuilder s, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr hwnd, System.Text.StringBuilder s, int max);
    public delegate bool EnumProc(IntPtr hwnd, IntPtr param);
    // Largest visible top-level window of pid that matches className (or any window if empty).
    public static IntPtr FindWindow(uint pid, string className, string titleMatch) {
        IntPtr best = IntPtr.Zero; long bestArea = 0;
        EnumWindows(delegate(IntPtr h, IntPtr p) {
            uint owner; GetWindowThreadProcessId(h, out owner);
            if (owner != pid || !IsWindowVisible(h)) return true;
            if (className != null && className.Length > 0) {
                var sb = new System.Text.StringBuilder(256);
                GetClassNameW(h, sb, 256);
                if (sb.ToString() != className) return true;
            }
            if (titleMatch != null && titleMatch.Length > 0) {
                var tb = new System.Text.StringBuilder(512);
                GetWindowTextW(h, tb, 512);
                string title = tb.ToString();
                if (titleMatch.StartsWith("=")) {
                    if (title != titleMatch.Substring(1)) return true;
                } else if (title.IndexOf(titleMatch, StringComparison.OrdinalIgnoreCase) < 0) return true;
            }
            RECT r; if (!GetWindowRect(h, out r)) return true;
            long area = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
            if (area > bestArea) { bestArea = area; best = h; }
            return true;
        }, IntPtr.Zero);
        return best;
    }
    public const uint LEFTDOWN = 0x0002, LEFTUP = 0x0004, RIGHTDOWN = 0x0008, RIGHTUP = 0x0010;
    public static void Click(int x, int y, bool right) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(120);
        mouse_event(right ? RIGHTDOWN : LEFTDOWN, 0, 0, 0, IntPtr.Zero);
        System.Threading.Thread.Sleep(70);
        mouse_event(right ? RIGHTUP : LEFTUP, 0, 0, 0, IntPtr.Zero);
    }
    public static void DoubleClick(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(120);
        for (int i = 0; i < 2; i++) {
            mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
            System.Threading.Thread.Sleep(35);
            mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
            System.Threading.Thread.Sleep(90);
        }
    }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "process '$ProcessName' is not running" }
$hwnd = [WlmClick]::FindWindow([uint32]$proc.Id, $Class, $TitleMatch)
if ($hwnd -eq [IntPtr]::Zero) { $hwnd = [WlmClick]::FindWindow([uint32]$proc.Id, "", $TitleMatch) }
if ($hwnd -eq [IntPtr]::Zero) { throw "no top-level window (class=$Class title~$TitleMatch)" }

$rect = New-Object WlmClick+RECT
if (-not [WlmClick]::GetWindowRect($hwnd, [ref]$rect)) { throw "GetWindowRect failed" }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top

if ($AbsX -ne -2147483648) {
  Write-Host "click absolute $AbsX,$AbsY"
  [void][WlmClick]::SetForegroundWindow($hwnd)
  Start-Sleep -Milliseconds 250
  if ($DoubleClick) { [WlmClick]::DoubleClick($AbsX, $AbsY) }
  else { [WlmClick]::Click($AbsX, $AbsY, [bool]$RightClick) }
} else {
  if ($X -lt 0 -or $Y -lt 0 -or $X -ge $w -or $Y -ge $h) {
    throw "point $X,$Y is outside the ${w}x${h} window"
  }
  [void][WlmClick]::SetForegroundWindow($hwnd)
  Start-Sleep -Milliseconds 400
  Write-Host "click $X,$Y (window at $($rect.Left),$($rect.Top) ${w}x${h})"
  if ($DoubleClick) {
    [WlmClick]::DoubleClick($rect.Left + $X, $rect.Top + $Y)
  } else {
    [WlmClick]::Click($rect.Left + $X, $rect.Top + $Y, [bool]$RightClick)
  }
}
Start-Sleep -Milliseconds $SettleMs

if (-not $NoCapture) {
  $captureArgs = @{
    ProcessName = $ProcessName
    OutDir = (Join-Path $PSScriptRoot "..\assets\reference")
  }
  if ($Label) { $captureArgs.Label = $Label } else { $captureArgs.Label = "click-$X-$Y" }
  & (Join-Path $PSScriptRoot "capture-window.ps1") @captureArgs
}
