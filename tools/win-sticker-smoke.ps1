# Offscreen check of the Windows sticker picker (no server, no sign-in): loads the built client, gives the picker a fake
# account state with real sticker pictures, renders it to PNG, and checks that animated stickers actually animate.
#   powershell -ExecutionPolicy Bypass -File win-sticker-smoke.ps1 -Bin <bin\Debug\net48> -Packs <folder with noto-faces, neofox> -Out <folder>
param([string]$Bin, [string]$Packs, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase
# PowerShell does not read the app's .exe.config, so resolve the client's own copies (SkiaSharp needs them).
Add-Type -TypeDefinition 'using System;using System.IO;using System.Reflection;public static class BinResolver{public static void On(string bin){AppDomain.CurrentDomain.AssemblyResolve+=(s,e)=>{var f=Path.Combine(bin,new AssemblyName(e.Name).Name+".dll");return File.Exists(f)?Assembly.LoadFrom(f):null;};}}'
[BinResolver]::On($Bin)
$app  = [Reflection.Assembly]::LoadFrom((Join-Path $Bin 'HearthLiveMessenger.exe'))
$core = [Reflection.Assembly]::LoadFrom((Join-Path $Bin 'HearthLiveMessenger.Core.dll'))
[void][Reflection.Assembly]::LoadFrom((Join-Path $Bin 'Newtonsoft.Json.dll'))
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$flags = [Reflection.BindingFlags]'Instance,NonPublic,Public'

$api = New-Object HearthLiveMessenger.Core.HearthApiClient 'http://127.0.0.1:9/'
$svc = [HearthLiveMessenger.Core.StickerService]::For($api)
$cache = $svc.GetType().GetField('_bytes', $flags).GetValue($svc)

# Two packs from the folders, every picture served from the cache under a fake path.
$packList = @()
foreach ($id in 'noto-faces', 'neofox') {
  $files = Get-ChildItem (Join-Path $Packs $id) -File | Where-Object { $_.Extension -in '.webp', '.png', '.gif' } | Select-Object -First 15
  $stickers = @()
  $n = 0
  foreach ($f in $files) {
    $n++
    $url = "/fake/$id/$n"
    $cache[$url] = [IO.File]::ReadAllBytes($f.FullName)
    $stickers += @{ id = "$id$n".PadRight(10, 'x'); emoji = ''; keywords = $f.BaseName; thumb = $url; url = $url }
  }
  $packList += @{ id = $id; title = $id; author = 'test'; licence = 'test'; cover = $stickers[0]; stickers = $stickers }
}
$json = @{ rev = 1; packs = $packList; favourites = @(); recents = @($packList[0].stickers[0..5]); mine = @() } | ConvertTo-Json -Depth 6
$state = [Newtonsoft.Json.JsonConvert]::DeserializeObject($json, [HearthLiveMessenger.Core.StickerState])
$svc.GetType().GetField('_state', $flags).SetValue($svc, $state)
$svc.GetType().GetProperty('Loaded').SetValue($svc, $true)

$pickerType = $app.GetType('HearthLiveMessenger.App.StickerPicker')
$onSticker = [Action[HearthLiveMessenger.Core.Sticker]] { param($s) }
$onGif = [Action[HearthLiveMessenger.Core.GifItem]] { param($g) }
[System.Threading.SynchronizationContext]::SetSynchronizationContext((New-Object System.Windows.Threading.DispatcherSynchronizationContext ([System.Windows.Threading.Dispatcher]::CurrentDispatcher)))
$picker = [Activator]::CreateInstance($pickerType, $flags, $null, @($svc, $onSticker, $onGif), $null)

$window = New-Object System.Windows.Window
$window.Width = 440; $window.Height = 420; $window.Left = -3000; $window.Top = -3000
$window.ShowActivated = $false; $window.ShowInTaskbar = $false; $window.WindowStyle = 'None'
$window.Background = [System.Windows.Media.Brushes]::AliceBlue
$window.Content = $picker
$window.Show()

function Pump([int]$ms) {
  $until = [DateTime]::UtcNow.AddMilliseconds($ms)
  while ([DateTime]::UtcNow -lt $until) {
    $frame = New-Object System.Windows.Threading.DispatcherFrame
    [System.Windows.Threading.Dispatcher]::CurrentDispatcher.BeginInvoke([System.Windows.Threading.DispatcherPriority]::Background, [Action]{ $frame.Continue = $false }) | Out-Null
    [System.Windows.Threading.Dispatcher]::PushFrame($frame)
    Start-Sleep -Milliseconds 20
  }
}
function Shot([string]$name) {
  $rtb = New-Object System.Windows.Media.Imaging.RenderTargetBitmap 880, 840, 192, 192, ([System.Windows.Media.PixelFormats]::Pbgra32)
  $rtb.Render($picker)
  $enc = New-Object System.Windows.Media.Imaging.PngBitmapEncoder
  $enc.Frames.Add([System.Windows.Media.Imaging.BitmapFrame]::Create($rtb))
  $path = Join-Path $Out $name
  $fs = [IO.File]::Create($path); $enc.Save($fs); $fs.Close()
  return (Get-FileHash $path -Algorithm SHA256).Hash
}
Pump 2500
$a = Shot 'win-stickers-recent-a.png'
Pump 700
$b = Shot 'win-stickers-recent-b.png'
$pickerType.GetMethod('ShowShelf', $flags).Invoke($picker, @('neofox'))
Pump 2000
[void](Shot 'win-stickers-neofox.png')
$pickerType.GetMethod('ShowShelf', $flags).Invoke($picker, @('packs'))
Pump 5000
[void](Shot 'win-stickers-packs.png')
$window.Close()
"animated: " + ($a -ne $b)
"done: " + (Get-ChildItem $Out -Filter 'win-stickers-*.png' | Measure-Object).Count + " pictures in $Out"
