# Seeds the real profile so the app signs in automatically from now on.
#
# Signs in over HTTP, mints a remember-device token, protects it with DPAPI
# (CurrentUser, same entropy as Core\SignInStore) and writes
# %LOCALAPPDATA%\HearthLiveMessenger\signin.json with all remember flags set.
#
# Credentials come from HEARTH_USER / HEARTH_PASS and are never written anywhere.
#
# Usage:
#   $env:HEARTH_USER="b"; $env:HEARTH_PASS="..."; powershell -ExecutionPolicy Bypass -File tools\seed-profile.ps1

param(
  [string]$Server = "https://call.cdsrv.com"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Security
$user = $env:HEARTH_USER
$pass = $env:HEARTH_PASS
if ([string]::IsNullOrEmpty($user) -or [string]::IsNullOrEmpty($pass)) {
  throw "set HEARTH_USER and HEARTH_PASS"
}

$base = $Server.TrimEnd("/")
$session = $null
$login = @{ username = $user; password = $pass } | ConvertTo-Json
Invoke-WebRequest -UseBasicParsing -Uri "$base/api/auth/login" -Method Post `
  -ContentType "application/json" -Body $login -SessionVariable session -TimeoutSec 30 | Out-Null

$remember = @{ label = "$env:COMPUTERNAME (seeded profile)" } | ConvertTo-Json
$device = Invoke-RestMethod -Uri "$base/api/auth/remember" -Method Post `
  -ContentType "application/json" -Body $remember -WebSession $session -TimeoutSec 30

$entropy = [Text.Encoding]::UTF8.GetBytes("HearthLiveMessenger.SignIn")
$protected = [Security.Cryptography.ProtectedData]::Protect(
  [Text.Encoding]::UTF8.GetBytes($device.token), $entropy,
  [Security.Cryptography.DataProtectionScope]::CurrentUser)

$state = [pscustomobject]@{
  serverUrl          = $base
  username           = $user
  rememberUsername   = $true
  rememberPassword   = $true
  signInAutomatically = $true
  deviceId           = $device.id
  protectedToken     = [Convert]::ToBase64String($protected)
}

$dir = Join-Path $env:LOCALAPPDATA "HearthLiveMessenger"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$path = Join-Path $dir "signin.json"
$state | ConvertTo-Json | Set-Content -Path $path -Encoding UTF8
Write-Host "seeded $path (device $($device.id))"
