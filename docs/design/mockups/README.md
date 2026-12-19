# Hearth / Ember UI redesign mockups

Made 15–16 December 2026 in the Claude Code session "Hearth/Ember UI redesign mockups" on nigg10.
**The v2 boards are the approved spec.** The v1 boards are kept for reference only.
Read [DECISIONS.md](DECISIONS.md) first: some things drawn on the boards were rejected later.

Published canvas (private to che): https://claude.ai/artifact/WH8RRzNTzhRifEeN1w7cx1

## Approved (v2)

| Board | Shows |
| --- | --- |
| `boards/MobileA.dc.html` | Chats, contacts, direct chat, attach sheet, message actions, group details, new chat/group, search and emoji (includes the v2.1 mute/notify/invite fix) |
| `boards/MobileB.dc.html` | Settings, appearance and skins, notifications, chats and calls, backup, two-step, pre-call, in-call |
| `boards/MobileC.dc.html` | Sign-in, first look, restore, incoming call, S23 and iPhone 13 landscape, wide layout, size table |
| `boards/DesktopA.dc.html` | Contact list, 1:1 and group conversations, status and tray menus, toast |
| `boards/DesktopB.dc.html` | Options pages, add contact / new group, call window |

## Earlier (v1, reference only)

`Main` (overview and feature map), `Desktop`, `Options`, `Ember` (interactive skin gallery), `Modern` (optional single-window desktop), `Variants` (Aero Faithful, Aero Touch, Ember Night), `Extra` (Retro Buddy, Pastel Cards, Terminal), `Portrait`, `Landscape`, `Hybrid` (Aero Faithful + Aero Touch, the direction che picked for mobile).

## Opening them

The boards are plain HTML and open in a browser. They reference a `support.js` that belongs to the canvas and is not included. The static boards draw without it; `Ember.dc.html` is interactive and shows raw `{{placeholders}}` without it, so view that one on the canvas.

`canvas.json` holds the board positions and titles on the canvas.

## Where each came from on nigg10

| Here | Original |
| --- | --- |
| `boards/` | `D:\Temp\claude\s\717629123955\scratchpad\cv\project\` |
| `renders/` | `D:\Temp\claude\s\717629123955\scratchpad\mk\` (screenshots of the desktop boards and v1 Options) |
| `generators/` | `D:\Temp\claude\s\717629123955\scratchpad\gen\` (Python that writes the v2 boards into `../cv/project/`, so that folder must exist first) |

The originals were left in place, but that is a temporary folder: treat this copy as the lasting one.
