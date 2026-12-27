#!/usr/bin/env bash
# Makes the website's screenshots (site/shots/*.webp, then assets/preview.webp and og.png) from the real windows and screens, with made-up people.
# Needs: node + playwright, python3, cwebp, xdotool, ImageMagick, an empty X display (DISPLAY=:9 with
# Xvfb :9 -screen 0 1920x1400x24), a release build of hearth-app, the Android SDK.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); repo=$(cd "$here/../.." && pwd)
work=${WORK:-$(mktemp -d)}; pics=$work/pics; desk=$work/desk; out=$repo/site/shots
mkdir -p "$desk" "$out"
python3 "$here/make_art.py"; node "$here/render.js" "$pics"
app=$repo/desktop/target/release/hearth-app
SLINT_SCALE_FACTOR=2 "$app" --demo-site="$desk" --pics="$pics" &
SLINT_SCALE_FACTOR=2 "$app" --demo-site="$desk" --pics="$pics" --looks &
wait
bash "$here/photo.sh" "$app" "$pics/canoe.jpg" "$desk/photo.png"
if [ -z "${NO_PHONE:-}" ]; then
  (cd "$repo/hearth-android" && SITE_PICS=$pics ./gradlew testDebugUnitTest --tests '*SiteShotTest' --tests '*SendScreenShotTest.phone')
fi
web() { cwebp -quiet -q 84 -sharp_yuv "$1" -o "$out/$2.webp"; }
rm -f "$desk"/{list,chat,signin,call-settings}.png
for f in "$desk"/*.png; do web "$f" "$(basename "$f" .png)"; done
phone=$repo/hearth-android/app/build/shots
for f in "$phone"/site-chat-*.png; do n=$(basename "$f" .png); web "$f" "phone-${n#site-chat-}"; done
for n in list group call ring contacts stickers; do web "$phone/site-$n.png" "phone-$n"; done
web "$phone/send-text.png" phone-photo
node "$here/page.js" "$repo/site" "$work"
cwebp -quiet -q 84 -sharp_yuv "$work/preview.png" -o "$repo/site/assets/preview.webp"; cp "$work/og.png" "$repo/site/assets/og.png"
du -sh "$out"
