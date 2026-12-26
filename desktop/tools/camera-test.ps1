# Two callers on this PC, to see what the camera costs and how it arrives: once with the graphics chip, once with the
# processor alone, once with the chip failing on purpose, once with the camera going off and on.
#   livekit-server --dev
#   cargo build --release -p hearth-call --features test-camera --example call_peer
#   powershell -ExecutionPolicy Bypass -File tools\camera-test.ps1 ws://<address>:7880
# The address must not be 127.0.0.1: video doesn't get through there. The results and the last pictures go to target\camera-test.
param([Parameter(Mandatory)][string]$Url, [string]$Exe = "$PSScriptRoot\..\target\release\examples\call_peer.exe")
$out = "$PSScriptRoot\..\target\camera-test"
New-Item -ItemType Directory -Force "$out\cam" | Out-Null
$out = (Resolve-Path $out).Path
Add-Type -AssemblyName System.Drawing

function Token($name) {
  $b = { param($bytes) [Convert]::ToBase64String($bytes).TrimEnd('=').Replace('+', '-').Replace('/', '_') }
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
  $body = '{"iss":"devkey","sub":"' + $name + '","nbf":' + ($now - 3600) + ',"exp":' + ($now + 86400) + ',"video":{"room":"camera-test","roomJoin":true,"canPublish":true,"canSubscribe":true}}'
  $text = (& $b ([Text.Encoding]::UTF8.GetBytes('{"alg":"HS256","typ":"JWT"}'))) + '.' + (& $b ([Text.Encoding]::UTF8.GetBytes($body)))
  $mac = New-Object Security.Cryptography.HMACSHA256 (, [Text.Encoding]::UTF8.GetBytes('secret'))
  $text + '.' + (& $b $mac.ComputeHash([Text.Encoding]::UTF8.GetBytes($text)))
}

# red, green, blue and grey stripes, and a white square that moves over them
$colours = 'Red', 'Lime', 'Blue', 'Gray'
foreach ($n in 0..59) {
  $picture = New-Object Drawing.Bitmap 1280, 720
  $g = [Drawing.Graphics]::FromImage($picture)
  foreach ($i in 0..3) { $g.FillRectangle((New-Object Drawing.SolidBrush ([Drawing.Color]::FromName($colours[$i]))), $i * 320, 0, 320, 720) }
  $g.FillRectangle([Drawing.Brushes]::White, $n * 18, 100 + $n * 6, 160, 160)
  $picture.Save("$out\cam\$('{0:d3}' -f $n).jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
  $g.Dispose(); $picture.Dispose()
}

$env:HEARTH_TEST_CAMERA = "$out\cam"
function Both($name, $seconds, $sizes, $settings) {
  foreach ($one in 'HEARTH_CAMERA_CPU', 'HEARTH_TEST_CHIP_FAILS', 'FLIP') { [Environment]::SetEnvironmentVariable($one, $settings[$one]) }
  $env:SHOWN = '64x64'; $env:CAMERA = 'on'; $env:SAVE = $null
  $sender = Start-Process $Exe "$Url $(Token 'sender') $seconds" -NoNewWindow -PassThru -RedirectStandardOutput "$out\$name-sender.txt" -RedirectStandardError "$out\$name-sender-log.txt"
  $env:FLIP = $null; $env:SHOWN = $sizes; $env:CAMERA = 'off'; $env:SAVE = "$out\$name.bmp"
  $watcher = Start-Process $Exe "$Url $(Token 'watcher') $seconds" -NoNewWindow -PassThru -RedirectStandardOutput "$out\$name-watcher.txt" -RedirectStandardError "$out\$name-watcher-log.txt"
  $null = $sender.Handle, $watcher.Handle  # or there are no exit codes
  $watcher.WaitForExit(); $sender.WaitForExit()
  "== ${name}: the sender ended with $($sender.ExitCode), the watcher with $($watcher.ExitCode)"
  'What the watcher got:'; Get-Content "$out\$name-watcher.txt"
  'The sender itself (it gets no pictures):'; Get-Content "$out\$name-sender.txt" | ForEach-Object { $_ -replace 'pictures.*ms, ', '' }
  Get-Content "$out\$name-sender-log.txt" | Select-String 'camera:|chip|panic' | Select-Object -First 15 | ForEach-Object { $_.Line }
  if (Test-Path "$out\$name.bmp") { $p = [Drawing.Image]::FromFile("$out\$name.bmp"); $p.Save("$out\$name.png"); $p.Dispose() }
  Start-Sleep 3
}
Both 'chip' 41 '1280x720,320x180' @{}
Both 'processor' 41 '1280x720,320x180' @{ HEARTH_CAMERA_CPU = '1' }
Both 'chip-fails' 31 '1280x720' @{ HEARTH_TEST_CHIP_FAILS = '300' }
Both 'off-and-on' 61 '1280x720' @{ FLIP = '3' }
