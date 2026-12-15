# Posts a message as a second, throwaway Hearth account so the desktop client's
# incoming paths (toast, inline emoticons, typing) can be tested without touching
# the user's own accounts.
#
# Creates the account once, creates a shared room with "b" once, then posts.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\peer-message.ps1 -Text "hello :)"

param(
  [Parameter(Mandatory = $true)][string]$Text,
  [string]$Server = "https://call.cdsrv.com",
  [string]$User = "hlmcheck42",
  [string]$Pass = "",
  [string]$Peer = "b",
  [string]$StateFile = (Join-Path $env:TEMP "hlm-peer-state.json")
)

$ErrorActionPreference = "Stop"
$base = $Server.TrimEnd("/")

# Credentials are never stored in the repository: environment first, then the
# git-ignored secrets.json beside the solution.
if ([string]::IsNullOrEmpty($Pass) -and $env:HEARTH_PEER_PASS) { $Pass = $env:HEARTH_PEER_PASS }
if ([string]::IsNullOrEmpty($Pass)) {
  $secretsPath = Join-Path (Join-Path $PSScriptRoot "..") "secrets.json"
  if (Test-Path $secretsPath) {
    $secrets = Get-Content $secretsPath -Raw | ConvertFrom-Json
    if ($secrets.peerUser) { $User = $secrets.peerUser }
    if ($secrets.peerPass) { $Pass = $secrets.peerPass }
  }
}
if ([string]::IsNullOrEmpty($Pass)) { throw "set HEARTH_PEER_PASS or add peerPass to secrets.json" }

function Login([string]$user, [string]$pass) {
  $session = $null
  $body = @{ username = $user; password = $pass } | ConvertTo-Json
  Invoke-WebRequest -UseBasicParsing -Uri "$base/api/auth/login" -Method Post `
    -ContentType "application/json" -Body $body -SessionVariable session -TimeoutSec 30 | Out-Null
  return $session
}

# Register on first use; a conflict just means it already exists.
try {
  $reg = @{ username = $User; password = $Pass; displayName = "Hearth check" } | ConvertTo-Json
  Invoke-WebRequest -UseBasicParsing -Uri "$base/api/auth/register" -Method Post `
    -ContentType "application/json" -Body $reg -TimeoutSec 30 | Out-Null
  Write-Host "registered $User"
} catch {
  Write-Host "$User already exists (or registration refused); continuing"
}

$session = Login $User $Pass

$state = $null
if (Test-Path $StateFile) { $state = Get-Content $StateFile -Raw | ConvertFrom-Json }

if (-not $state -or -not $state.roomId -or -not $state.isDm) {
  $card = (Invoke-RestMethod -Uri "$base/api/users/lookup?q=$Peer" -WebSession $session -TimeoutSec 30).user
  if (-not $card) { throw "peer '$Peer' not found" }

  # A direct message works because the two accounts are contacts.
  $room = (Invoke-RestMethod -Uri "$base/api/users/$($card.id)/dm" -Method Post -ContentType "application/json" `
      -Body "{}" -WebSession $session -TimeoutSec 30).room

  $state = [pscustomobject]@{ roomId = $room.id; peerId = $card.id; isDm = $true }
  $state | ConvertTo-Json | Set-Content -Path $StateFile -Encoding UTF8
  Write-Host "opened DM $($room.id) with $Peer"
}

$payload = @{ body = $Text } | ConvertTo-Json
Invoke-RestMethod -Uri "$base/api/rooms/$($state.roomId)/messages" -Method Post `
  -ContentType "application/json" -Body $payload -WebSession $session -TimeoutSec 30 | Out-Null

Write-Host "posted to $($state.roomId)"
