# Reproducible extraction of Windows Live Messenger visual assets.
# Source is read-only, under Program Files. Output goes to .\assets (git-ignored).
# Usage:  powershell -ExecutionPolicy Bypass -File tools\extract-wlm-assets.ps1
param(
  [string]$Source = "C:\Program Files (x86)\Windows Live\Messenger",
  [string]$OutDir = (Join-Path $PSScriptRoot "..\assets")
)

$ErrorActionPreference = "Stop"
$OutDir = [IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$pngDir = Join-Path $OutDir "png"
$mctDir = Join-Path $OutDir "mct"
New-Item -ItemType Directory -Force -Path $pngDir, $mctDir | Out-Null

# ---- 1. Carve every embedded PNG out of msgsres.dll (skin strips, badges, emoticons) ----
$res = Join-Path $Source "msgsres.dll"
if (-not (Test-Path $res)) { throw "msgsres.dll not found at $res" }
$b = [IO.File]::ReadAllBytes($res)
$count = 0
for ($i = 0; $i -lt $b.Length - 8; $i++) {
  if (-not ($b[$i] -eq 0x89 -and $b[$i+1] -eq 0x50 -and $b[$i+2] -eq 0x4E -and $b[$i+3] -eq 0x47)) { continue }
  $p = $i + 8; $end = -1
  while ($p -lt $b.Length - 12) {
    $len = [int]$b[$p] * 16777216 + [int]$b[$p+1] * 65536 + [int]$b[$p+2] * 256 + [int]$b[$p+3]
    $type = [Text.Encoding]::ASCII.GetString($b, $p + 4, 4)
    if ($type -eq 'IEND') { $end = $p + 12 - 1; break }
    if ($len -lt 0 -or $p + 12 + $len -gt $b.Length) { break }
    $p = $p + 12 + $len
  }
  if ($end -lt 0) { continue }
  $size = $end - $i + 1
  if ($size -lt 40) { continue }
  $w = [int]$b[$i+16] * 16777216 + [int]$b[$i+17] * 65536 + [int]$b[$i+18] * 256 + [int]$b[$i+19]
  $h = [int]$b[$i+20] * 16777216 + [int]$b[$i+21] * 65536 + [int]$b[$i+22] * 256 + [int]$b[$i+23]
  $fmt = "{0:D3}_{1}x{2}_{3}.png" -f $count, $w, $h, $i
  $bytes = New-Object byte[] $size
  [Array]::Copy($b, $i, $bytes, 0, $size)
  [IO.File]::WriteAllBytes((Join-Path $pngDir $fmt), $bytes)
  $count++
  $i = $end
}
Write-Host "carved $count PNGs -> $pngDir"

# ---- 2. Unpack .mct content packs (Microsoft Cabinet) ----
Get-ChildItem $Source -Filter *.mct -File | ForEach-Object {
  $dst = Join-Path $mctDir $_.BaseName
  New-Item -ItemType Directory -Force -Path $dst | Out-Null
  & expand.exe $_.FullName -F:* $dst | Out-Null
  Write-Host ("unpacked {0} -> {1}" -f $_.Name, $dst)
}

# ---- 3. Copy the shipped sound effects verbatim (WMA) ----
$snd = Join-Path $OutDir "sounds"
New-Item -ItemType Directory -Force -Path $snd | Out-Null
Get-ChildItem $Source -Filter *.wma -File | ForEach-Object { Copy-Item $_.FullName $snd -Force }
$soundsCab = Join-Path $mctDir "sounds"
if (Test-Path $soundsCab) { Get-ChildItem $soundsCab -Filter *.wma -File | ForEach-Object { Copy-Item $_.FullName $snd -Force } }
Write-Host "sounds -> $snd"

# ---- 4. Record the real contact-list geometry from the user's own WLM profile ----
$key = "HKCU:\Software\Microsoft\MSNMessenger"
if (Test-Path $key) {
  $p = Get-ItemProperty $key
  if ($p.MainWindowRect -is [byte[]] -and $p.MainWindowRect.Length -ge 16) {
    $r = $p.MainWindowRect
    $rect = [pscustomobject]@{
      left   = [BitConverter]::ToInt32($r, 0)
      top    = [BitConverter]::ToInt32($r, 4)
      right  = [BitConverter]::ToInt32($r, 8)
      bottom = [BitConverter]::ToInt32($r, 12)
    }
    $rect | ConvertTo-Json | Set-Content (Join-Path $OutDir "window-rect.json") -Encoding utf8
    Write-Host ("contact list rect: {0}x{1}" -f ($rect.right - $rect.left), ($rect.bottom - $rect.top))
  }
}
Write-Host "done: $OutDir"
