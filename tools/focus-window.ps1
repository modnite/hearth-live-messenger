# Focuses (and optionally restores) a process window using the AttachThreadInput
# workaround, because SetForegroundWindow alone is refused when the calling
# process does not own the current foreground window.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File tools\focus-window.ps1
#   powershell -ExecutionPolicy Bypass -File tools\focus-window.ps1 -Keys "{ENTER}"
#
# -Keys accepts Windows.Forms.SendKeys syntax and is sent after the window is
# confirmed foreground. Prints "focus=ok|fail".

param(
  [string]$ProcessName = "msnmsgr",
  [string]$Keys = "",
  [int]$SettleMs = 300
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms

if (-not ("WlmFocus" -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WlmFocus {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);

    public static bool Force(IntPtr hwnd) {
        uint unused = 0, unused2 = 0;
        uint targetThread = GetWindowThreadProcessId(hwnd, out unused);
        uint fgThread = GetWindowThreadProcessId(GetForegroundWindow(), out unused2);
        if (fgThread != targetThread) AttachThreadInput(fgThread, targetThread, true);
        ShowWindow(hwnd, 9); // SW_RESTORE
        BringWindowToTop(hwnd);
        // Alt press/release unlocks the foreground lock imposed on background processes.
        keybd_event(0x12, 0, 0, IntPtr.Zero);
        keybd_event(0x12, 0, 2, IntPtr.Zero);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        if (fgThread != targetThread) AttachThreadInput(fgThread, targetThread, false);
        System.Threading.Thread.Sleep(250);
        return GetForegroundWindow() == hwnd;
    }
}
"@
}

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) { throw "process '$ProcessName' is not running" }
$hwnd = $proc.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) { throw "no main window" }

$ok = [WlmFocus]::Force($hwnd)
Write-Host ("focus=" + $(if ($ok) { "ok" } else { "fail" }))

if ($Keys -and $ok) {
  Start-Sleep -Milliseconds $SettleMs
  [System.Windows.Forms.SendKeys]::SendWait($Keys)
  Start-Sleep -Milliseconds $SettleMs
}

if (-not $ok) { exit 1 }
