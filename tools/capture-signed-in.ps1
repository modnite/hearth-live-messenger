# Signs the app in through its own panel and captures the contact-list window.
# Credentials come from HEARTH_USER / HEARTH_PASS (never stored).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\capture-signed-in.ps1 -Label contact1

param(
  [Parameter(Mandatory = $true)][string]$Label,
  [string]$RunDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-run"),
  [string]$DataDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-signedin"),
  [string]$Server = "https://call.cdsrv.com",
  [int]$SettleSeconds = 8,
  [string]$News = "",
  [int]$ClickX = -1,
  [int]$ClickY = -1,
  [switch]$DoubleClick,
  [string]$TypeText = "",
  [int]$Click2X = -1,
  [int]$Click2Y = -1,
  [string]$AfterKeys = "",
  [string]$ExternalRoom = "",
  [string]$ExternalText = "",
  [string]$ToastText = "",
  [string]$ResizeTo = "",
  [string]$PeerText = "",
  [switch]$AutoSignIn,
  [switch]$Options,
  [string]$Attach = "",
  [int]$WaitAfterClick = 800,
  [int]$WaitAfterKeys = 1200
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$exe = Join-Path $RunDir "HearthLiveMessenger.exe"

$user = $env:HEARTH_USER
$pass = $env:HEARTH_PASS
if (-not $AutoSignIn -and ([string]::IsNullOrEmpty($user) -or [string]::IsNullOrEmpty($pass))) {
  throw "set HEARTH_USER and HEARTH_PASS (or use -AutoSignIn with a seeded profile)"
}

& powershell -ExecutionPolicy Bypass -File (Join-Path $root "tools\build-local.ps1") | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "build failed" }

Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | ForEach-Object {
  try { $_.Kill(); $_.WaitForExit(4000) } catch { }
}
Start-Sleep -Milliseconds 800
for ($wipeTry = 1; $wipeTry -le 4; $wipeTry++) {
  try { if (Test-Path $RunDir) { Remove-Item $RunDir -Recurse -Force -ErrorAction Stop }; break }
  catch { Start-Sleep -Milliseconds 700; if ($wipeTry -eq 4) { throw } }
}
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
for ($copyTry = 1; $copyTry -le 4; $copyTry++) {
  try {
    Copy-Item (Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48\*") $RunDir -Recurse -Force
    break
  }
  catch {
    Start-Sleep -Milliseconds 600
    if ($copyTry -eq 4) { throw }
  }
}

if ($AutoSignIn) {
  # Use the real profile: seeded once by tools\seed-profile.ps1, signs in itself.
  Remove-Item Env:HLM_DATA_DIR -ErrorAction SilentlyContinue
} else {
  if (Test-Path $DataDir) { Remove-Item $DataDir -Recurse -Force }
  New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
  $env:HLM_DATA_DIR = $DataDir
}

$extra = @()
if ($News) { $extra = @("--news", "`"$News`"") }
if ($ToastText) { $extra += @("--toast", "`"$ToastText`"") }
if ($Options) { $extra += @("--options") }
if ($Attach) { $extra += @("--attach", "`"$Attach`"") }
$launchArgs = if ($AutoSignIn) {
  @("--no-tray", "--no-placement", "--server", $Server) + $extra
} else {
  @("--no-tray", "--no-placement", "--no-auto-signin", "--server", $Server) + $extra
}
$app = Start-Process -FilePath $exe -ArgumentList $launchArgs -PassThru
Start-Sleep -Seconds 3

if (-not $AutoSignIn) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class CapForeground
{
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
for ($fgTry = 0; $fgTry -lt 5; $fgTry++) {
  $app.Refresh()
  if ($app.MainWindowHandle) {
    [CapForeground]::ShowWindow($app.MainWindowHandle, 9) | Out-Null
    [CapForeground]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
  }
  Start-Sleep -Milliseconds 300
  if ([CapForeground]::GetForegroundWindow() -eq $app.MainWindowHandle) { break }
}

$ws = New-Object -ComObject WScript.Shell
$ws.SendKeys($user)
Start-Sleep -Milliseconds 300
$ws.SendKeys("{TAB}")
Start-Sleep -Milliseconds 200
$ws.SendKeys($pass)
Start-Sleep -Milliseconds 200
$ws.SendKeys("{ENTER}")
}

Start-Sleep -Seconds $SettleSeconds

if ($ClickX -ge 0) {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class CapClick
{
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, UIntPtr e);
    public static void Click(IntPtr h, int cx, int cy, bool doubleClick)
    {
        RECT r; GetWindowRect(h, out r);
        SetForegroundWindow(h);
        System.Threading.Thread.Sleep(200);
        SetCursorPos(r.Left + 8 + cx, r.Top + 31 + cy);
        System.Threading.Thread.Sleep(150);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(60);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
        if (doubleClick)
        {
            System.Threading.Thread.Sleep(120);
            mouse_event(2, 0, 0, 0, UIntPtr.Zero);
            System.Threading.Thread.Sleep(60);
            mouse_event(4, 0, 0, 0, UIntPtr.Zero);
        }
    }
}
"@
  for ($i = 0; $i -lt 40; $i++) {
    $app.Refresh()
    if ($app.MainWindowHandle) { break }
    Start-Sleep -Milliseconds 200
  }
  if (-not $app.MainWindowHandle) { throw "no window handle to click" }
  [CapClick]::Click($app.MainWindowHandle, $ClickX, $ClickY, $DoubleClick.IsPresent)
  Start-Sleep -Milliseconds 800
  if ($Click2X -ge 0) {
    $app.Refresh()
    [CapClick]::Click($app.MainWindowHandle, $Click2X, $Click2Y, $false)
    Start-Sleep -Milliseconds $WaitAfterClick
  }
  if ($TypeText) {
    $ws2 = New-Object -ComObject WScript.Shell
    Start-Sleep -Milliseconds 300
    $ws2.SendKeys($TypeText)
    Start-Sleep -Milliseconds 300
  }
  if ($AfterKeys) {
    $ws2 = New-Object -ComObject WScript.Shell
    $ws2.SendKeys($AfterKeys)
    Start-Sleep -Milliseconds $WaitAfterKeys
  }
  if ($ExternalRoom -and $ExternalText) {
    $base = $Server.TrimEnd("/")
    $session = $null
    $login = @{ username = $user; password = $pass } | ConvertTo-Json
    Invoke-WebRequest -UseBasicParsing -Uri "$base/api/auth/login" -Method Post `
      -ContentType "application/json" -Body $login -SessionVariable session -TimeoutSec 30 | Out-Null
    $payload = @{ body = $ExternalText } | ConvertTo-Json
    Invoke-RestMethod -Uri "$base/api/rooms/$ExternalRoom/messages" -Method Post `
      -ContentType "application/json" -Body $payload -WebSession $session -TimeoutSec 30 | Out-Null
    Start-Sleep -Milliseconds 2500
  }
}

  if ($ResizeTo) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class CapResize
{
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
    public static void Apply(int w, int h)
    {
        IntPtr fg = GetForegroundWindow();
        SetWindowPos(fg, IntPtr.Zero, 40, 40, w, h, 0x0004);
    }
}
"@
    $parts = $ResizeTo.Split("x")
    [CapResize]::Apply([int]$parts[0], [int]$parts[1])
    Start-Sleep -Milliseconds 900
  }

if ($PeerText) {
  & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "peer-message.ps1") -Text $PeerText | Select-Object -Last 1
  Start-Sleep -Milliseconds 2500
}

$state = Join-Path $DataDir "signin.json"
if (-not (Test-Path $state)) { throw "sign-in did not complete (no state file)" }

& powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "capture-window.ps1") -Label $Label -ProcessName HearthLiveMessenger | Select-Object -Last 2

Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
