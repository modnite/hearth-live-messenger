# Cuts the conversation header band into fixed and stretchable plates.
#
# Capture coordinates: the window capture has a shadow margin of (8,31); the
# client area is 469 px wide and starts at capture (8,31). The menu strip is
# 30 px, then the band starts (capture y=61). The installed client keeps the
# display picture and dropdown at fixed coordinates and stretches only the
# artwork to their right, so the band is split at client x=182: a 1:1 left
# plate (sky, dropdown, green peer frame) and a 287 px right plate scaled with
# the window. The right plate comes from a live capture whose info bar is empty,
# which gives the panel background without baked text; the name, status,
# security note and shield are drawn over it.
#
# Also cuts the bottom-left "my picture" frame with a transparent picture hole,
# the default silhouette, the security shield and the composer toolbar.

param(
  [string]$Reference = "assets\reference",
  [string]$OutDir = "src\HearthLiveMessenger.App\Assets"
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$defX = 8
$defY = 31

function Load([string]$path) {
  return [System.Drawing.Bitmap]::FromFile((Resolve-Path $path).Path)
}

function New-Rgba([int]$w, [int]$h) {
  return New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
}

function Crop([System.Drawing.Bitmap]$source, [int]$cx, [int]$cy, [int]$w, [int]$h, [System.Drawing.Bitmap]$target) {
  $g = [System.Drawing.Graphics]::FromImage($target)
  $g.DrawImage($source,
    (New-Object System.Drawing.Rectangle 0, 0, $w, $h),
    (New-Object System.Drawing.Rectangle ($cx + $defX), ($cy + $defY), $w, $h),
    [System.Drawing.GraphicsUnit]::Pixel)
  $g.Dispose()
}

function ClearOuterBackground([System.Drawing.Bitmap]$bmp, [int]$tolerance) {
  $w = $bmp.Width; $h = $bmp.Height
  $visited = New-Object 'bool[,]' $w, $h
  $queue = New-Object System.Collections.Generic.Queue[object]
  for ($x = 0; $x -lt $w; $x++) {
    foreach ($y in @(0, ($h - 1))) {
      if (-not $visited[$x, $y]) { $visited[$x, $y] = $true; $queue.Enqueue(@($x, $y)) }
    }
  }
  for ($y = 0; $y -lt $h; $y++) {
    foreach ($x in @(0, ($w - 1))) {
      if (-not $visited[$x, $y]) { $visited[$x, $y] = $true; $queue.Enqueue(@($x, $y)) }
    }
  }
  while ($queue.Count -gt 0) {
    $p = $queue.Dequeue(); $px = $p[0]; $py = $p[1]
    $c = $bmp.GetPixel($px, $py)
    foreach ($d in @(@(1,0), @(-1,0), @(0,1), @(0,-1))) {
      $nx = $px + $d[0]; $ny = $py + $d[1]
      if ($nx -lt 0 -or $ny -lt 0 -or $nx -ge $w -or $ny -ge $h) { continue }
      if ($visited[$nx, $ny]) { continue }
      $nc = $bmp.GetPixel($nx, $ny)
      $diff = [Math]::Max([Math]::Abs($c.R - $nc.R), [Math]::Max([Math]::Abs($c.G - $nc.G), [Math]::Abs($c.B - $nc.B)))
      if ($diff -le $tolerance) { $visited[$nx, $ny] = $true; $queue.Enqueue(@($nx, $ny)) }
    }
  }
  for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
      if ($visited[$x, $y]) {
        $c = $bmp.GetPixel($x, $y)
        $bmp.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, $c.R, $c.G, $c.B))
      }
    }
  }
}
$state  = Load (Join-Path $Reference "states\im-1to1-with-message_485x422.png")
$live   = Load (Join-Path $Reference "wlm-xsl-485_IMWindowClass_485x422.png")
$hidden = Load (Join-Path $Reference "wlm-hidden-485_IMWindowClass_485x422.png")
$wide = Load (Join-Path $Reference "wlm-xsl-760_IMWindowClass_760x560.png")

# --- peer picture frame, separated from the sky ------------------------------
# The band background is now one continuous plate (below), so the frame is a
# transparent-backed overlay: sky pixels are keyed out by blueness and the
# picture hole is cleared for the live avatar. Client (20,39) 146x134.
$frame = New-Rgba 146 134
Crop $state 20 39 146 134 $frame
for ($y = 0; $y -lt 134; $y++) {
  for ($x = 0; $x -lt 146; $x++) {
    $c = $frame.GetPixel($x, $y)
    $dr = $c.B - $c.R
    $a = 255
    if ($dr -gt 20) {
      $a = 255 - [int](($dr - 20) * 10)
      if ($a -lt 0) { $a = 0 }
    }
    if ($a -lt 255) {
      $frame.SetPixel($x, $y, [System.Drawing.Color]::FromArgb($a, $c.R, $c.G, $c.B))
    }
  }
}
# Picture hole (inside the 1 px border): local (27..120, 20..113).
for ($y = 20; $y -le 113; $y++) {
  for ($x = 27; $x -le 120; $x++) {
    $frame.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
  }
}
$frame.Save((Join-Path $OutDir "im-peer-frame.png"), [System.Drawing.Imaging.ImageFormat]::Png)
# --- stretchable right plate -------------------------------------------------
# Taken from the 760 px client capture, which has no info bar at all, then
# un-stretched back to the 485 px geometry. The baked contact name/status are
# removed only where their ink is (vertical interpolation inside each glyph
# column), so the sky keeps its gradient and diagonal streaks; a rectangular
# fill across the whole name row was visible at wide sizes.
$right = New-Rgba 287 135
$gr = [System.Drawing.Graphics]::FromImage($right)
$gr.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
$gr.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
$gr.DrawImage($wide,
  (New-Object System.Drawing.Rectangle 0, 0, 287, 135),
  (New-Object System.Drawing.Rectangle 190, 61, 562, 135),
  [System.Drawing.GraphicsUnit]::Pixel)
$gr.Dispose()

# Remove the baked name/status with a smooth horizontal gradient between the
# clean left and right edges of the plate, feathered into the sky above and
# below so there is no rectangular seam (the earlier hard-edged fill was the
# "distortion" visible around the live name).
$orig = New-Rgba 287 135
$go = [System.Drawing.Graphics]::FromImage($orig)
$go.DrawImageUnscaled($right, 0, 0)
$go.Dispose()

# Interpolate each column vertically between the clean rows above and below
# the text, then feather into the untouched sky at both edges. This keeps the
# horizontal sky gradient and removes the baked name without a flat bar.
for ($x = 0; $x -lt 287; $x++) {
  $ct = $right.GetPixel($x, 13)
  $cb = $right.GetPixel($x, 47)
  for ($y = 14; $y -le 46; $y++) {
    $t = ($y - 13) / 34.0
    $fr = $ct.R + ($cb.R - $ct.R) * $t
    $fg = $ct.G + ($cb.G - $ct.G) * $t
    $fb = $ct.B + ($cb.B - $ct.B) * $t
    $alpha = 1.0
    if ($y -lt 18) { $alpha = ($y - 14) / 4.0 }
    elseif ($y -gt 42) { $alpha = (46 - $y) / 4.0 }
    $o = $orig.GetPixel($x, $y)
    $r = [int][Math]::Round($o.R + ($fr - $o.R) * $alpha)
    $g = [int][Math]::Round($o.G + ($fg - $o.G) * $alpha)
    $b = [int][Math]::Round($o.B + ($fb - $o.B) * $alpha)
    $right.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $r, $g, $b))
  }
}$right.Save((Join-Path $OutDir "im-band-right.png"), [System.Drawing.Imaging.ImageFormat]::Png)
$wide.Dispose()

# --- compact band used when display pictures are hidden ----------------------
# Client band is 79 px, name at client (28,21). Erase the name from the sky.
$compact = New-Rgba 469 79
Crop $hidden 0 30 469 79 $compact
for ($y = 15; $y -le 40; $y++) {
  $c0 = $compact.GetPixel(10, $y)
  $c1 = $compact.GetPixel(300, $y)
  for ($x = 11; $x -le 299; $x++) {
    $t = ($x - 10) / 290.0
    $r = [int][Math]::Round($c0.R + ($c1.R - $c0.R) * $t)
    $g = [int][Math]::Round($c0.G + ($c1.G - $c0.G) * $t)
    $b = [int][Math]::Round($c0.B + ($c1.B - $c0.B) * $t)
    $compact.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(255, $r, $g, $b))
  }
}
$compact.Save((Join-Path $OutDir "im-band-compact.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# --- my picture frame: same art as the peer's, cut from the white area -------
# Client (22,219); inner picture hole (25,17) 94x94.
$mine = New-Rgba 146 132
Crop $state 22 219 146 132 $mine
for ($y = 17; $y -le 110; $y++) {
  for ($x = 25; $x -le 118; $x++) {
    $mine.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
  }
}
$mine.Save((Join-Path $OutDir "im-my-tile.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# --- default silhouette shown when an account has no picture ----------------
$default = New-Rgba 94 94
Crop $state 47 59 94 94 $default
$default.Save((Join-Path $OutDir "im-avatar-default.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# Same silhouette on the white backdrop of the bottom-left frame.
$defaultMine = New-Rgba 94 94
Crop $state 47 236 94 94 $defaultMine
$defaultMine.Save((Join-Path $OutDir "im-avatar-default-mine.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# --- small display-picture plates -------------------------------------------
# The small peer frame is the large green frame scaled to 56x56 (the client's
# own small art has the same proportions); its picture hole scales with it.
$smallSrc = New-Rgba 132 132
Crop $state 28 41 132 132 $smallSrc
$mineSmallSource = New-Rgba 80 70
Crop (Load (Join-Path $Reference "wlmbothsmall2_IMWindowClass_485x422.png")) 22 277 80 70 $mineSmallSource
# Use the client's own small green frame (from the bottom-left tile) rather
# than scaling the big one, which desaturates the thin ring.
$frameSmall = New-Rgba 56 58
$gs = [System.Drawing.Graphics]::FromImage($frameSmall)
$gs.CompositingMode = [System.Drawing.Drawing2D.CompositingMode]::SourceCopy
$gs.DrawImage($mineSmallSource, (New-Object System.Drawing.Rectangle 0, 0, 56, 58),
  12, 8, 56, 58, [System.Drawing.GraphicsUnit]::Pixel)
$gs.Dispose()
$frameSmall.Save((Join-Path $OutDir "im-peer-frame-small.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# The peer's own dropdown, cut out of the fixed plate so small mode can draw
# it independently (small mode hides the fixed plate to drop the large frame).
$peerChev = New-Rgba 24 26
Crop $state 4 53 24 26 $peerChev
# Remove the rectangular sky patch; flood-fill the connected background.
ClearOuterBackground $peerChev 18
$peerChev.Save((Join-Path $OutDir "im-peer-chevron.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# My picture's chevron (silver circle) and the small bottom-left frame, cut
# from a live small-size capture so their gradient surrounds match.
$smallLive = Load (Join-Path $Reference "wlmbothsmall2_IMWindowClass_485x422.png")
$myChev = New-Rgba 24 24
Crop $smallLive 5 293 24 24 $myChev
ClearOuterBackground $myChev 14
$myChev.Save((Join-Path $OutDir "im-my-chevron.png"), [System.Drawing.Imaging.ImageFormat]::Png)

$mineSmall = New-Rgba 80 70
Crop $smallLive 22 277 80 70 $mineSmall
for ($y = 15; $y -le 58; $y++) {
  for ($x = 18; $x -le 59; $x++) {
    $mineSmall.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
  }
}
$mineSmall.Save((Join-Path $OutDir "im-my-tile-small.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# --- security shield at the head of the warning -----------------------------
$shield = New-Rgba 20 16
Crop $state 182 124 20 16 $shield
$shield.Save((Join-Path $OutDir "im-note-shield.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# --- composer toolbar --------------------------------------------------------
# Client (177,323) 275x28, i.e. capture (185,354).
$toolbar = New-Rgba 275 28
Crop $live 177 323 275 28 $toolbar
$toolbar.Save((Join-Path $OutDir "im-toolbar.png"), [System.Drawing.Imaging.ImageFormat]::Png)

# One clean column of the toolbar strip, used to extend the gradient when the
# window is wider than the fixed icon art.
$tbBg = New-Rgba 1 28
for ($y = 0; $y -lt 28; $y++) {
  $tbBg.SetPixel(0, $y, $toolbar.GetPixel(270, $y))
}
$tbBg.Save((Join-Path $OutDir "im-toolbar-bg.png"), [System.Drawing.Imaging.ImageFormat]::Png)

$state.Dispose(); $live.Dispose(); $hidden.Dispose()
$right.Dispose(); $compact.Dispose(); $mine.Dispose()
$default.Dispose(); $defaultMine.Dispose(); $shield.Dispose(); $toolbar.Dispose(); $tbBg.Dispose(); $smallSrc.Dispose(); $frameSmall.Dispose(); $peerChev.Dispose(); $myChev.Dispose(); $mineSmall.Dispose(); $smallLive.Dispose()

"wrote band plates, my tile, default avatar, shield and toolbar"
