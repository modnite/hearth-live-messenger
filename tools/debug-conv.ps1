# One-off: signs in, opens a conversation, captures, and prints the app's
# debug log. Kept separate from the capture script while diagnosing.
param(
  [string]$Label = "debug",
  [int]$ClickX = 80,
  [int]$ClickY = 231,
  [string]$TypeText = ""
)

$ErrorActionPreference = "Stop"
$root = "V:\hearth-live-messenger"
$run = Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-dbg"
$data = Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-dbg-data"
$log = Join-Path $env:TEMP "hlm-errors.log"

Write-Host "kill"
Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Seconds 2

Write-Host "copy"
if (Test-Path $run) { Remove-Item $run -Recurse -Force -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Force -Path $run | Out-Null
Copy-Item (Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48\*") $run -Recurse -Force

if (Test-Path $data) { Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue }
New-Item -ItemType Directory -Force -Path $data | Out-Null
$env:HLM_DATA_DIR = $data
if (Test-Path $log) { Remove-Item $log -Force -ErrorAction SilentlyContinue }

Write-Host "launch"
$app = Start-Process -FilePath (Join-Path $run "HearthLiveMessenger.exe") `
  -ArgumentList @("--no-tray", "--no-placement", "--no-auto-signin", "--server", "https://call.cdsrv.com") -PassThru
Start-Sleep -Seconds 3

$ws = New-Object -ComObject WScript.Shell
$ws.SendKeys("b"); Start-Sleep -Milliseconds 300
$ws.SendKeys("{TAB}"); Start-Sleep -Milliseconds 200
$ws.SendKeys($env:HEARTH_PASS); Start-Sleep -Milliseconds 200
$ws.SendKeys("{ENTER}")
Start-Sleep -Seconds 7

Write-Host "click"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class DbgClick
{
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
    public static void Click(IntPtr h, int cx, int cy)
    {
        RECT r; GetWindowRect(h, out r);
        SetCursorPos(r.Left + 8 + cx, r.Top + 31 + cy);
        System.Threading.Thread.Sleep(150);
        mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4,0,0,0,UIntPtr.Zero);
        System.Threading.Thread.Sleep(150);
        mouse_event(2,0,0,0,UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4,0,0,0,UIntPtr.Zero);
    }
}
"@
$app.Refresh()
[DbgClick]::Click($app.MainWindowHandle, $ClickX, $ClickY)
Start-Sleep -Seconds 3
if ($TypeText) {
  $ws2 = New-Object -ComObject WScript.Shell
  $ws2.SendKeys($TypeText)
  Start-Sleep -Milliseconds 400
  $ws2.SendKeys("{ENTER}")
  Start-Sleep -Seconds 2
}

Write-Host "log"
if (Test-Path $log) { Get-Content $log } else { Write-Host "no log" }

& powershell -ExecutionPolicy Bypass -File (Join-Path $root "tools\capture-window.ps1") -Label $Label -ProcessName HearthLiveMessenger -OutDir (Join-Path $env:TEMP "hlm-dbg-out") | Select-Object -Last 2

Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
