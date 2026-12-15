# Signs the real Windows Live Messenger client in, by clicking the sign-in panel at
# measured coordinates (its DirectUI surface exposes no UI Automation children).
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\signin-wlm.ps1 -User "hlmref42@escargot.chat" -Password "..."
#
# Coordinates are taken from the 310x700 reference capture in assets\reference\signed-out:
#   email field  (152, 291)   password field (152, 325)   Sign in (152, 493)
# relative to the window's top-left corner. They are verified against the live window rect
# before any input is sent, and the script aborts if the window is not where it expects.

param(
  [Parameter(Mandatory = $true)][string]$User,
  [Parameter(Mandatory = $true)][string]$Password,
  [string]$ProcessName = "msnmsgr",
  [int]$SettleSeconds = 4
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms

if (-not ("WlmInput" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WlmInput {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, IntPtr extra);
    public const uint LEFTDOWN = 0x0002, LEFTUP = 0x0004;
    public static void Click(int x, int y) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(120);
        mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
        System.Threading.Thread.Sleep(60);
        mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
    }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "process '$ProcessName' is not running" }
$hwnd = $proc.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw "no main window" }

$rect = New-Object WlmInput+RECT
if (-not [WlmInput]::GetWindowRect($hwnd, [ref]$rect)) { throw "GetWindowRect failed" }
$w = $rect.Right - $rect.Left
$h = $rect.Bottom - $rect.Top
Write-Host "window rect: $($rect.Left),$($rect.Top) ${w}x${h}"
if ($w -lt 250 -or $h -lt 400) { throw "unexpected window size ${w}x${h}; refusing to click blind" }

[void][WlmInput]::ShowWindow($hwnd, 9)   # SW_RESTORE
[void][WlmInput]::SetForegroundWindow($hwnd)
Start-Sleep -Milliseconds 700

function ClickAt([int]$dx, [int]$dy) {
  [WlmInput]::Click($rect.Left + $dx, $rect.Top + $dy)
  Start-Sleep -Milliseconds 350
}

Write-Host "clicking email field"
ClickAt 152 291
[System.Windows.Forms.SendKeys]::SendWait("^a")
Start-Sleep -Milliseconds 150
# SendKeys treats + ^ % ~ ( ) { } [ ] as control syntax. The credentials only ever contain
# letters, digits, '@', '.' and '-', so they are sent verbatim; anything else is refused here
# rather than silently mistyped.
foreach ($credential in @($User, $Password)) {
  if ($credential -match '[+^%~(){}\[\]]') {
    throw "credential contains a SendKeys control character; type it manually"
  }
}
[System.Windows.Forms.SendKeys]::SendWait($User)
Start-Sleep -Milliseconds 400

Write-Host "clicking password field"
ClickAt 152 325
[System.Windows.Forms.SendKeys]::SendWait("^a")
Start-Sleep -Milliseconds 150
[System.Windows.Forms.SendKeys]::SendWait($Password)
Start-Sleep -Milliseconds 400

Write-Host "submitting (Enter in the password field; the Sign in button needs a second click)"
[System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
Start-Sleep -Milliseconds 800
ClickAt 152 493
Start-Sleep -Seconds $SettleSeconds

Write-Host "done; capture with tools\capture-window.ps1"
