# linux-shots

Render the Linux (Avalonia) client under Xvfb, signed in to a local seeded Hearth server, and save PNGs.

    ./shots.sh [OUT_DIR]          # default ./out; builds Release, seeds, launches, clicks, captures
    NO_BUILD=1 ./shots.sh out     # reuse the last build ($HEARTH_SHOTS_STATE/bin, default /tmp/hearth-shots/bin)
    KEEP=1 ./shots.sh out         # leave Xvfb (:99) and the client running afterwards (DISPLAY=:99 to inspect)

`shots.sh` calls `seed.sh` first (safe to re-run): it starts the Hearth server from
`/home/user/hearth-server/server` on http://localhost:8080 (`npx tsx`, data in `/tmp/hearth-shots/data`,
open registration, no LiveKit), seeds `seed.mjs` data and keeps mira/jonas online, sam away, priya busy
through background sockets (`/tmp/hearth-shots/hold.pid`). Stop with
`kill $(cat /tmp/hearth-shots/server.pid /tmp/hearth-shots/hold.pid)`.

Seed data: user `bee` (display name "b", avatar, message "Writing the new skin spec"; the server needs
usernames of 3+ characters, so `b` itself is impossible), contacts mira, jonas, priya, sam, lee, noor, pending
request from kai, a 1:1 with Mira (8 messages, a reply, reactions) and the group "Weekend plans". Passwords are
in `accounts.txt` (generated on first run, local test accounts only).

Output: `00-screen.png` (whole screen), `01-signin`, `02-contacts`, `03-conversation-mira`,
`04-conversation-group`, `05-options`, `06-call` (one PNG per window, found by title with `xdotool search`).

After a UI change, edit the variables at the top of `shots.sh`: window title regexes and the pixel
offsets used to double-click the Mira/group rows, open Options (click on the avatar tile) and press Call.
Windows are moved apart before capture because there is no compositor (`import` reads screen pixels).
Sign-in is done by typing into the form (username has focus, Tab, password, Enter), with a fresh
`HLM_DATA_DIR` per run. The toast window shares the title "Hearth Live Messenger" with the main window.
