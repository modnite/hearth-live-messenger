#!/usr/bin/env bash
# Starts a local Hearth server on :8080 (if not running), seeds sample data, and keeps the
# other users' presence alive in the background. Idempotent. State: $STATE (default /tmp/hearth-shots).
set -euo pipefail
# NOTE: the server requires usernames of 3+ chars, so the signed-in user "b" is account `bee` (display name "b").
HERE="$(cd "$(dirname "$0")" && pwd)"
SERVER_DIR="${HEARTH_SERVER_DIR:-/home/user/hearth-server/server}"
STATE="${HEARTH_SHOTS_STATE:-/tmp/hearth-shots}"
PORT="${HEARTH_PORT:-8080}"
URL="http://localhost:$PORT"
mkdir -p "$STATE"

if ! curl -fs "$URL/api/server/info" >/dev/null 2>&1; then
  [ -d "$SERVER_DIR/node_modules" ] || (cd "$SERVER_DIR" && npm install --no-audit --no-fund)
  echo "starting Hearth server on $URL"
  (cd "$SERVER_DIR" && PORT=$PORT DATA_DIR="$STATE/data" REGISTRATION=open NODE_ENV=development \
     nohup npx tsx src/index.ts >"$STATE/server.log" 2>&1 & echo $! >"$STATE/server.pid")
  for _ in $(seq 1 60); do curl -fs "$URL/api/server/info" >/dev/null 2>&1 && break; sleep 1; done
  curl -fs "$URL/api/server/info" >/dev/null || { echo "server did not start; see $STATE/server.log"; exit 1; }
fi

node "$HERE/seed.mjs" "$URL"

# presence holder (mira+jonas online, sam away, priya busy; lee/noor/kai offline)
if [ -f "$STATE/hold.pid" ] && kill -0 "$(cat "$STATE/hold.pid")" 2>/dev/null; then
  echo "presence holder already running"
else
  nohup node "$HERE/seed.mjs" --hold "$URL" >"$STATE/hold.log" 2>&1 &
  echo $! >"$STATE/hold.pid"
fi
echo "done. stop with: kill \$(cat $STATE/server.pid) \$(cat $STATE/hold.pid)"
