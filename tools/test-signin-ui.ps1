# Drives the real sign-in panel through the real UI: types the account, toggles
# "Remember my password", presses Enter, waits for the signed-in surface, then
# signs out again. Proves the panel wiring, the account layer and the UI state
# switch all agree, without touching the repository's credentials.
#
# Usage:
#   $env:HEARTH_USER = "..."; $env:HEARTH_PASS = "..."
#   powershell -ExecutionPolicy Bypass -File tools\test-signin-ui.ps1
#
# HEARTH_URL defaults to the value used by the other live checks.

param(
  [string]$RunDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-run"),
  [string]$DataDir = (Join-Path $env:LOCALAPPDATA "Temp\opencode\hlm-signin-ui"),
  [string]$Server = $env:HEARTH_URL,
  [int]$TimeoutSeconds = 30
)

$ErrorActionPreference = "Stop"
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot ".."))
$exe = Join-Path $RunDir "HearthLiveMessenger.exe"
$statePath = Join-Path $DataDir "signin.json"

$user = $env:HEARTH_USER
$pass = $env:HEARTH_PASS
if ([string]::IsNullOrEmpty($user) -or [string]::IsNullOrEmpty($pass)) {
  throw "set HEARTH_USER and HEARTH_PASS"
}
if ([string]::IsNullOrEmpty($Server)) { $Server = "https://call.cdsrv.com" }

Add-Type -TypeDefinition @"
using System;
using System.Drawing;
using System.Runtime.InteropServices;

public static class UiProbe
{
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    public static Color Pixel(IntPtr hwnd, int x, int y)
    {
        RECT r;
        if (!GetWindowRect(hwnd, out r)) return Color.Empty;
        int w = r.Right - r.Left, h = r.Bottom - r.Top;
        if (w <= 0 || h <= 0) return Color.Empty;
        using (Bitmap bmp = new Bitmap(w, h))
        {
            using (Graphics g = Graphics.FromImage(bmp))
            {
                IntPtr hdc = g.GetHdc();
                bool ok = PrintWindow(hwnd, hdc, 2);
                if (!ok) PrintWindow(hwnd, hdc, 0);
                g.ReleaseHdc(hdc);
            }
            if (x < 0 || y < 0 || x >= w || y >= h) return Color.Empty;
            return bmp.GetPixel(x, y);
        }
    }
}
"@ -ReferencedAssemblies System.Drawing

function Stop-App {
  Get-Process HearthLiveMessenger -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 400
}

function Assert($condition, $message) {
  if (-not $condition) { throw "FAIL: $message" }
  Write-Host "  ok  $message"
}

function Wait-ForWindow($app, [int]$seconds = 10) {
  $deadline = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 150
    $app.Refresh()
    if ($app.HasExited) { throw "app exited early" }
    if ($app.MainWindowHandle -ne 0) { return $app.MainWindowHandle }
  }
  throw "app never showed a window"
}

# Header sky in the signed-out state, flat pale panel when signed in.
# Window coordinates: the client area starts at (8,31) at 100 % DPI.
function Get-State($hwnd) {
  $sky = [UiProbe]::Pixel($hwnd, 20, 43)
  if ($sky.R -gt 230 -and $sky.B -gt 240) { return "signedin" }
  return "signin"
}

function Send-Keys([string]$keys) {
  $shell = New-Object -ComObject WScript.Shell
  $shell.SendKeys($keys)
  Start-Sleep -Milliseconds 250
}

# ---------------------------------------------------------------- setup
& powershell -ExecutionPolicy Bypass -File (Join-Path $root "tools\build-local.ps1") | Select-Object -Last 2
if ($LASTEXITCODE -ne 0) { throw "build failed" }

Stop-App
if (Test-Path $RunDir) { Remove-Item $RunDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
Copy-Item (Join-Path $root "src\HearthLiveMessenger.App\bin\Debug\net48\*") $RunDir -Recurse
if (Test-Path $DataDir) { Remove-Item $DataDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
$env:HLM_DATA_DIR = $DataDir

# ---------------------------------------------------------------- launch
Write-Host "launch (signed-out)"
$app = Start-Process -FilePath $exe -ArgumentList @("--no-tray", "--no-placement", "--no-auto-signin", "--server", $Server) -PassThru
$hwnd = Wait-ForWindow $app
[UiProbe]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 400
Assert ((Get-State $hwnd) -eq "signin") "starts on the sign-in panel"

# ---------------------------------------------------------------- type and submit
Write-Host "sign in through the panel"
Send-Keys $user
Send-Keys "{TAB}"
Send-Keys $pass
Send-Keys "{TAB}{TAB}"     # Remember me -> Remember my password
Send-Keys " "              # tick it
Send-Keys "{ENTER}"

$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
$state = "signin"
while ((Get-Date) -lt $deadline) {
  Start-Sleep -Milliseconds 500
  $app.Refresh()
  if ($app.HasExited) { throw "app exited during sign-in" }
  $state = Get-State $hwnd
  if ($state -eq "signedin") { break }
}
Assert ($state -eq "signedin") "the panel switches to the signed-in surface"

# ---------------------------------------------------------------- persistence
Write-Host "remembered device"
Assert (Test-Path $statePath) "the state file was written"
$saved = Get-Content $statePath -Raw | ConvertFrom-Json
Assert ($saved.rememberPassword -eq $true) "Remember my password was recorded"
Assert ($saved.signInAutomatically -eq $false) "automatic sign-in stays off unless asked for"
Assert (-not [string]::IsNullOrEmpty($saved.deviceId)) "a device id was stored"
Assert (-not [string]::IsNullOrEmpty($saved.protectedToken)) "a protected token was stored"
Assert (-not ($saved | ConvertTo-Json -Depth 5).Contains($pass)) "the password is not in the state file"

# ---------------------------------------------------------------- sign out
Write-Host "sign out link"
Stop-App
Start-Sleep -Milliseconds 200

# Restart with auto sign-in so the restore path is exercised too, then use the link.
$app = Start-Process -FilePath $exe -ArgumentList @("--no-tray", "--no-placement", "--server", $Server) -PassThru
$hwnd = Wait-ForWindow $app
Start-Sleep -Milliseconds 300

# The restart only auto-signs-in when the user asked for it; turn it on in the file.
Stop-App
$saved.signInAutomatically = $true
$saved | ConvertTo-Json -Depth 5 | Set-Content -Path $statePath -Encoding UTF8
$app = Start-Process -FilePath $exe -ArgumentList @("--no-tray", "--no-placement", "--server", $Server) -PassThru
$hwnd = Wait-ForWindow $app

$deadline = (Get-Date).AddSeconds($TimeoutSeconds)
$state = "signin"
while ((Get-Date) -lt $deadline) {
  Start-Sleep -Milliseconds 500
  $app.Refresh()
  $state = Get-State $hwnd
  if ($state -eq "signedin") { break }
}
Assert ($state -eq "signedin") "a restart signs in automatically from the stored device"

# "Sign out" is a link at client (16,200); the frame offset is (8,31).
Write-Host "click Sign out"
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class UiClick
{
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);

    public static void Click(IntPtr h, int clientX, int clientY)
    {
        RECT r;
        POINT old;
        GetWindowRect(h, out r);
        GetCursorPos(out old);
        int x = r.Left + 8 + clientX;   // 8 px frame at 100 % DPI
        int y = r.Top + 31 + clientY;   // 31 px caption
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(120);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(120);
        SetCursorPos(old.X, old.Y);
    }
}
"@
[UiClick]::Click($hwnd, 20, 205)
Start-Sleep -Milliseconds 1500
Assert ((Get-State $hwnd) -eq "signin") "Sign out returns to the sign-in panel"

# ---------------------------------------------------------------- cleanup
Stop-App
Remove-Item $statePath -Force -ErrorAction SilentlyContinue
Write-Host "all sign-in UI checks passed"
