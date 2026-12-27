#!/usr/bin/env bash
# Draws on a photo in the desktop photo editor: photo.sh APP PHOTO OUT.png (needs an empty X display, xdotool and ImageMagick)
set -euo pipefail
SLINT_SCALE_FACTOR=2 "$1" --demo-send="$2" & app=$!
trap 'kill $app 2>/dev/null' EXIT
sleep 4; xdotool windowfocus "$(xdotool search --onlyvisible --name . | tail -1)"   # no window manager to do it
tap() { xdotool mousemove "$1" "$2"; sleep .2; xdotool click 1; sleep .6; }
drag() {
  xdotool mousemove "$1" "$2"; sleep .2; xdotool mousedown 1
  for i in $(seq 1 12); do xdotool mousemove $(($1 + ($3 - $1) * i / 12)) $(($2 + ($4 - $2) * i / 12)); sleep .03; done
  xdotool mouseup 1; sleep .4
}
tap 1442 64                                   # draw
tap 584 1327; drag 870 520 1360 760           # a ring around the canoe
tap 433 1327; drag 690 1030 900 780           # an arrow to it
tap 1650 64; tap 1546 64                      # done, then write
xdotool type --delay 60 "Here at 7"; sleep .5
tap 719 1328; tap 1009 1328                   # blue, boxed
xdotool key Escape; sleep .5; drag 860 692 710 1082   # done typing, then down to the arrow
xdotool mousemove 1719 1399; sleep .3
import -window root -crop 1720x1400+0+0 +repage "$3"
