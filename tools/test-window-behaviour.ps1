# Exercises the single-instance / close-to-tray / placement behaviour the way the
# client behaves. Runs the app from a local copy because .NET will not run it
# from the V: share.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\test-window-behaviour.ps1

param(
  [string]$RunDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-run")
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$exe = Join-Path $RunDir "HearthLiveMessenger.exe"
$placementFile = Join-Path $env:LOCALAPPDATA "HearthLiveMessenger\placement.txt"
$WM_CLOSE = 0x0010
$SWP_NOSIZE = 0x0001
$SWP_NOZORDER = 0x0004

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class WinTest
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")]
    public static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);
}
"@

function Stop-App {
  Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 400
}

function Start-App {
  param([string[]]$AppArgs = @())
  if ($AppArgs.Count -gt 0) {
    $p = Start-Process -FilePath $exe -ArgumentList $AppArgs -PassThru
  } else {
    $p = Start-Process -FilePath $exe -PassThru
  }
  $deadline = (Get-Date).AddSeconds(10)
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 150
    $p.Refresh()
    if ($p.HasExited) { throw "app exited before showing a window" }
    if ($p.MainWindowHandle -ne 0) { return $p }
  }
  throw "app never showed a window"
}

function Wait-ForHandle {
  param($Process, [int]$Seconds = 10)
  $deadline = (Get-Date).AddSeconds($Seconds)
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 150
    $Process.Refresh()
    if ($Process.HasExited) { return [IntPtr]::Zero }
    if ($Process.MainWindowHandle -ne 0) { return $Process.MainWindowHandle }
  }
  return [IntPtr]::Zero
}

function Assert($condition, $message) {
  if (-not $condition) { throw "FAIL: $message" }
  Write-Host "  ok  $message"
}

# ---------------------------------------------------------------- setup
& powershell -ExecutionPolicy Bypass -File (Join-Path $root "tools\build-local.ps1") | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "build failed" }

Stop-App
if (Test-Path $RunDir) { Remove-Item $RunDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
Copy-Item (Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48\*") $RunDir -Recurse
if (Test-Path $placementFile) { Remove-Item $placementFile -Force }

# ------------------------------------------------- 1. close hides to tray
Write-Host "close-to-tray"
$app = Start-App
Assert ($app.MainWindowHandle -ne 0) "first launch shows its window"
$handle = $app.MainWindowHandle
[WinTest]::SendMessage($handle, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 700
$app.Refresh()
Assert (-not $app.HasExited) "process stays alive after close"
Assert ($app.MainWindowHandle -eq 0) "window is hidden"

# ---------------------------------------------- 2. second launch restores
Write-Host "single instance"
$second = Start-Process -FilePath $exe -PassThru
if (-not $second.WaitForExit(8000)) { throw "second launch did not exit" }
Assert ($second.ExitCode -eq 0) "second launch exits with code 0"
$restored = Wait-ForHandle -Process $app
Assert ($restored -ne [IntPtr]::Zero) "first window comes back"
Assert ([WinTest]::IsWindowVisible($restored)) "first window is visible"

# ------------------------------------------- 3. --no-tray close really exits
Write-Host "no-tray"
Stop-App
$plain = Start-App -AppArgs @("--no-tray", "--no-placement")
$plainHandle = $plain.MainWindowHandle
[WinTest]::SendMessage($plainHandle, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$exited = $plain.WaitForExit(5000)
Assert $exited "close exits the process when the tray is off"

# ------------------------------------------------- 4. placement round-trip
Write-Host "placement"
if (Test-Path $placementFile) { Remove-Item $placementFile -Force }
$moving = Start-App -AppArgs @("--no-tray")
$movingHandle = $moving.MainWindowHandle
[WinTest]::SetWindowPos($movingHandle, [IntPtr]::Zero, 100, 80, 0, 0, $SWP_NOSIZE -bor $SWP_NOZORDER) | Out-Null
Start-Sleep -Milliseconds 300
[WinTest]::SendMessage($movingHandle, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Assert ($moving.WaitForExit(5000)) "window closed cleanly"
Assert (Test-Path $placementFile) "placement was saved"
$saved = [IO.File]::ReadAllText($placementFile)
Write-Host "  saved: $saved"
$parts = $saved.Split(',')
Assert ([math]::Abs([double]$parts[0] - 100) -le 1) "saved x is 100"
Assert ([math]::Abs([double]$parts[1] - 80) -le 1) "saved y is 80"

$reopened = Start-App -AppArgs @("--no-tray")
$rect = New-Object 'WinTest+RECT'
[WinTest]::GetWindowRect($reopened.MainWindowHandle, [ref]$rect) | Out-Null
Write-Host ("  reopened at {0},{1} {2}x{3}" -f $rect.Left, $rect.Top, ($rect.Right - $rect.Left), ($rect.Bottom - $rect.Top))
Assert ([math]::Abs($rect.Left - 100) -le 1) "reopened at x=100"
Assert ([math]::Abs($rect.Top - 80) -le 1) "reopened at y=80"
[WinTest]::SendMessage($reopened.MainWindowHandle, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
$reopened.WaitForExit(5000) | Out-Null

Stop-App
Write-Host "all window-behaviour checks passed"
