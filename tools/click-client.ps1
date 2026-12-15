# Sends a click directly to a window's DirectUI surface via window messages.
#
# The real Windows Live Messenger is a DirectUI app whose controls expose no UI Automation
# children, and it cannot be clicked reliably with the physical mouse when another window is
# covering it (the terminal that runs these scripts, for instance). Posting WM_*BUTTON*
# messages to the DirectUI child bypasses window layering and focus entirely.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\click-client.ps1 -X 70 -Y 254 -Label add-contact
#
# Coordinates are CLIENT coordinates of the top-level window (image coordinates minus the
# non-client offset, which is 8,31 for this skin at 100 % DPI).

param(
  [Parameter(Mandatory = $true)][int]$X,
  [Parameter(Mandatory = $true)][int]$Y,
  [string]$ProcessName = "msnmsgr",
  [string]$Label = "",
  [int]$SettleMs = 1200,
  [switch]$DoubleClick,
  [switch]$RightClick
)

$ErrorActionPreference = "Stop"

if (-not ("WlmMsg" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WlmMsg {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);

    public const uint WM_MOUSEMOVE = 0x0200;
    public const uint WM_LBUTTONDOWN = 0x0201, WM_LBUTTONUP = 0x0202, WM_LBUTTONDBLCLK = 0x0203;
    public const uint WM_RBUTTONDOWN = 0x0204, WM_RBUTTONUP = 0x0205;

    public static IntPtr LParam(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }

    public static void Click(IntPtr target, int x, int y, bool right, bool dbl) {
        IntPtr lp = LParam(x, y);
        SendMessageW(target, WM_MOUSEMOVE, IntPtr.Zero, lp);
        if (right) {
            SendMessageW(target, WM_RBUTTONDOWN, (IntPtr)2, lp);
            SendMessageW(target, WM_RBUTTONUP, IntPtr.Zero, lp);
            return;
        }
        SendMessageW(target, WM_LBUTTONDOWN, (IntPtr)1, lp);
        if (dbl) {
            SendMessageW(target, WM_LBUTTONUP, IntPtr.Zero, lp);
            SendMessageW(target, WM_LBUTTONDBLCLK, (IntPtr)1, lp);
        }
        SendMessageW(target, WM_LBUTTONUP, IntPtr.Zero, lp);
    }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "process '$ProcessName' is not running" }

$top = $proc.MainWindowHandle
if ($top -eq [IntPtr]::Zero) { throw "no main window" }

# Walk down to the DirectUI child: MSBLWindowClass -> "Main Window Class" -> "DirectUIHWND".
$pane = [WlmMsg]::FindWindowExW($top, [IntPtr]::Zero, "Main Window Class", $null)
$target = if ($pane -ne [IntPtr]::Zero) {
  $dui = [WlmMsg]::FindWindowExW($pane, [IntPtr]::Zero, "DirectUIHWND", $null)
  if ($dui -ne [IntPtr]::Zero) { $dui } else { $pane }
} else { $top }

Write-Host ("target hwnd: 0x{0:X}  click client {1},{2}" -f [int64]$target, $X, $Y)
[WlmMsg]::Click($target, $X, $Y, [bool]$RightClick, [bool]$DoubleClick)
Start-Sleep -Milliseconds $SettleMs

if ($Label -ne "") {
  & (Join-Path $PSScriptRoot "capture-window.ps1") -ProcessName $ProcessName `
      -OutDir (Join-Path $PSScriptRoot "..\assets\reference") -Label $Label
}
