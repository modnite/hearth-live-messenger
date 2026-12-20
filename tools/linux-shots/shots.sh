#!/usr/bin/env bash
# Builds the Linux client, runs it under Xvfb signed in to the local seeded Hearth server and saves PNGs.
#   ./shots.sh [OUT_DIR]        (default ./out)
# Env: NO_BUILD=1 skip the build; KEEP=1 leave Xvfb+client running afterwards; DISPLAY_NUM=99; SCREEN=1600x1000x24
set -uo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$(mkdir -p "${1:-$HERE/out}" && cd "${1:-$HERE/out}" && pwd)"
export PATH=/opt/dotnet:$PATH DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
STATE="${HEARTH_SHOTS_STATE:-/tmp/hearth-shots}"
CLIENT_PROJ="${CLIENT_PROJ:-$HERE/../../linux/HearthLiveMessenger.Linux}"
DISPLAY_NUM="${DISPLAY_NUM:-99}"; SCREEN="${SCREEN:-1600x1000x24}"

# ---- things to tweak when the UI changes ---------------------------------------------------
USER_NAME=bee                          # account in accounts.txt (display name "b")
MAIN_TITLE='^Hearth Live Messenger$'   # contact list window title (regex)
MIRA_TITLE='^Mira - Conversation$'      # 1:1 conversation window title (regex)
GROUP_TITLE='^Weekend plans - Conversation$'
OPTIONS_TITLE='^Options$'
CALL_TITLE=' - Call$'
# Pixel offsets INSIDE the contact list window (relative to its top-left). Contacts are sorted by
# presence (online first), so rows change with the UI: re-measure from out/02-contacts.png if clicks miss.
MIRA_ROW_X=100;  MIRA_ROW_Y=275
GROUP_ROW_X=100; GROUP_ROW_Y=194
OPTIONS_KEYS=""                         # optional xdotool keys that open Options instead of a click
OPTIONS_CLICK_X=39; OPTIONS_CLICK_Y=39   # my avatar tile in the contact list opens Options (0,0 = use OPTIONS_KEYS)
CALL_BUTTON_X=22; CALL_BUTTON_Y=15     # "Call" in the conversation toolbar (offset in the Mira window); 0,0 = skip
# Window placement so the windows never overlap (import grabs screen pixels; there is no compositor).
APPEARANCE_X=52; APPEARANCE_Y=131      # "Appearance" in the Options page list (offset in Options); 0,0 = skip
ADD_CONTACT_X=226; ADD_CONTACT_Y=88     # add-contact icon in the contact-list header
NEW_GROUP_X=256; NEW_GROUP_Y=88         # new-group icon
STATUS_X=140; STATUS_Y=31               # my name: opens the status menu
DIALOG_POS="900 560"
MAIN_POS="20 20"; MIRA_POS="360 20"; GROUP_POS="360 400"; OPTIONS_POS="900 20"; CALL_POS="900 520"
# -----------------------------------------------------------------------------------------------

export DISPLAY=":$DISPLAY_NUM"
log() { echo "[shots] $*"; }
PIDS=()
cleanup() { [ "${KEEP:-0}" = 1 ] && return; for p in "${PIDS[@]:-}"; do [ -n "$p" ] && kill "$p" 2>/dev/null; done; }
trap cleanup EXIT

"$HERE/seed.sh" >/dev/null || { echo "seeding failed"; exit 1; }
PASS="$(awk -v u="$USER_NAME" '$1==u{print $2}' "$HERE/accounts.txt")"

if [ "${NO_BUILD:-0}" != 1 ]; then
  log "building (Release)"
  dotnet build "$CLIENT_PROJ" -c Release -o "$STATE/bin" 2>&1 | grep -E "error|Error\(s\)" | sort -u | head -n 10
  [ -f "$STATE/bin/hearth-live-messenger.dll" ] || { echo "build failed"; exit 1; }
fi

if ! xdpyinfo -display "$DISPLAY" >/dev/null 2>&1; then
  log "starting Xvfb $DISPLAY $SCREEN"
  Xvfb "$DISPLAY" -screen 0 "$SCREEN" >"$STATE/xvfb.log" 2>&1 &
  PIDS+=($!); sleep 1.5
fi

rm -rf "$STATE/appdata"; mkdir -p "$STATE/appdata"
log "launching client"
HLM_DATA_DIR="$STATE/appdata" HEARTH_URL=http://localhost:8080 \
  dotnet "$STATE/bin/hearth-live-messenger.dll" >"$STATE/client.log" 2>&1 &
PIDS+=($!)

# wait_win REGEX [SECONDS] -> prints window id
wait_win() { local i id; for ((i=0; i<${2:-20}*4; i++)); do id=$(xdotool search --onlyvisible --name "$1" 2>/dev/null | head -n 1); [ -n "$id" ] && { echo "$id"; return 0; }; sleep 0.25; done; return 1; }
geom() { xdotool getwindowgeometry --shell "$1" 2>/dev/null; }
snap() { # snap WINID NAME
  [ -n "$1" ] && import -window "$1" "$OUT/$2.png" && log "saved $2.png"; }
place() { xdotool windowmove "$1" $2; }

MAIN=$(wait_win "$MAIN_TITLE" 30) || { echo "main window never appeared"; cat "$STATE/client.log"; exit 1; }
place "$MAIN" "$MAIN_POS"; sleep 0.5
xdotool windowfocus "$MAIN" 2>/dev/null; sleep 0.3
snap "$MAIN" 01-signin
# username has focus on open; Tab moves to password
xdotool type --delay 40 "$USER_NAME"; xdotool key Tab; xdotool type --delay 40 "$PASS"; xdotool key Return
sleep 6
snap "$MAIN" 02-contacts

# double-click helper: dclick WINID X Y
dclick() { xdotool mousemove --window "$1" "$2" "$3"; sleep 0.2; xdotool click --repeat 2 --delay 80 1; }

dclick "$MAIN" "$MIRA_ROW_X" "$MIRA_ROW_Y"
if MIRA=$(wait_win "$MIRA_TITLE" 8); then place "$MIRA" "$MIRA_POS"; sleep 1; snap "$MIRA" 03-conversation-mira
else log "Mira window did not open (adjust MIRA_ROW_*)"; fi

dclick "$MAIN" "$GROUP_ROW_X" "$GROUP_ROW_Y"
if GROUP=$(wait_win "$GROUP_TITLE" 8); then place "$GROUP" "$GROUP_POS"; sleep 1; snap "$GROUP" 04-conversation-group
else log "group window did not open (adjust GROUP_ROW_*)"; fi

# options window
xdotool windowfocus "$MAIN" 2>/dev/null
if [ "$OPTIONS_CLICK_X" != 0 ]; then xdotool mousemove --window "$MAIN" "$OPTIONS_CLICK_X" "$OPTIONS_CLICK_Y"; xdotool click 1; else xdotool key $OPTIONS_KEYS; fi
if OPT=$(wait_win "$OPTIONS_TITLE" 5); then place "$OPT" "$OPTIONS_POS"; sleep 1; snap "$OPT" 05-options
else log "options window did not open"; fi

# call window (needs a call button position; calls cannot connect here, the window still opens)
if [ "$CALL_BUTTON_X" != 0 ] && [ -n "${MIRA:-}" ]; then
  xdotool mousemove --window "$MIRA" "$CALL_BUTTON_X" "$CALL_BUTTON_Y"; xdotool click 1
  if CALL=$(wait_win "$CALL_TITLE" 5); then place "$CALL" "$CALL_POS"; sleep 1; snap "$CALL" 06-call; else log "call window did not open"; fi
fi

# extras: Options > Appearance, the dialogs from the contact-list header, the status menu
if [ -n "${OPT:-}" ] && [ "$APPEARANCE_X" != 0 ]; then
  xdotool mousemove --window "$OPT" "$APPEARANCE_X" "$APPEARANCE_Y"; xdotool click 1; sleep 0.8; snap "$OPT" 07-options-appearance
fi
[ -n "${OPT:-}" ] && { xdotool windowfocus "$OPT" 2>/dev/null; xdotool key Escape; sleep 0.8; }   # Options is modal
for extra in "$ADD_CONTACT_X $ADD_CONTACT_Y ^Add.a.contact$ 08-add-contact" "$NEW_GROUP_X $NEW_GROUP_Y ^New.group$ 09-new-group"; do
  set -- $extra
  [ "$1" = 0 ] && continue
  xdotool windowfocus "$MAIN" 2>/dev/null; xdotool mousemove --window "$MAIN" "$1" "$2"; xdotool click 1
  if W=$(wait_win "$3" 5); then place "$W" "$DIALOG_POS"; sleep 0.8; snap "$W" "$4"; xdotool windowfocus "$W" 2>/dev/null; sleep 0.2; xdotool key Escape; sleep 0.5; else log "$4 did not open"; fi
done
if [ "$STATUS_X" != 0 ]; then
  xdotool windowfocus "$MAIN" 2>/dev/null; xdotool mousemove --window "$MAIN" "$STATUS_X" "$STATUS_Y"; xdotool click 1; sleep 0.8
  eval "$(xdotool getwindowgeometry --shell "$MAIN")"
  import -window root -crop 330x260+"$X"+"$Y" "$OUT/10-status-menu.png" && log "saved 10-status-menu.png"
  xdotool key Escape
fi

sleep 0.5
import -window root "$OUT/00-screen.png" && log "saved 00-screen.png"
xdotool search --onlyvisible --name '' 2>/dev/null | while read -r w; do n=$(xdotool getwindowname "$w" 2>/dev/null); [ -n "$n" ] && echo "  window $w: $n"; done | head -n 20
log "done -> $OUT"
