param(
  [string]$Text = "Example555@hotmail.com",
  [string]$Work = (Join-Path $env:TEMP "hlm-probe")
)

$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force -Path $Work | Out-Null
Push-Location $Work
try {
  foreach ($size in 11, 12) {
    $out = "placeholder-$size.png"
    & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "render-text.ps1") `
      -Text $Text -Size $size -Color 6D6D6D -Bg FFFFFF -W 200 -H 24 -InkX 0 -InkY 0 -Out $out
  }
}
finally {
  Pop-Location
}
