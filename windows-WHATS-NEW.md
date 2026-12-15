# Hearth Live Messenger: what's new

A round of polish on top of your build. The look is the same pixel-faithful Messenger 2009; this pass fixes what was rough or unfinished and brings it up to date for modern Windows.

## Looks right on modern screens
- **Sharp text at 125%, 150% and higher scaling.** All the GDI+ text (labels, names, typed text in the fields) used to be drawn at 100% and stretched by Windows, which blurred it. It's now rasterised at the screen's real size. At 100% nothing changes: every pixel is the same as before.
- **Smoother art at in-between scales.** At 125% and 150%, the skin used to double some rows of pixels and not others, which looked jagged. It's smoothed there now, and stays pixel-exact at 100% and 200%.
- **Per-monitor DPI** on Windows 10 and 11: drag a window to a monitor with different scaling and it redraws crisply. Windows 7 behaves as before.

## It's Hearth now
- Window titles, the tray icon, its menu and balloon, and the toast pop-up all say **Hearth Live Messenger**. The toast's old title was baked into its image, so it's now drawn live in the same spot.
- Sign-in asks for a **Hearth username**, which is what the server actually signs in with. The grey hint, the heading and the error messages all match, and the hint stays in the same italic grey as "Enter your password".

## Behaves like Messenger did
- **Taskbar flashing.** A new message in a chat that's open but not in front flashes its taskbar button, with no toast on top of it.
- **Busy means quiet.** While you're Busy there are no sounds and no toast pop-ups, but unread counts still show on the contact list.
- **Automatic Away.** After 5 minutes without keyboard or mouse you go Away, and you're back to Available as soon as you return. It never overrides a status you picked yourself, and you can switch it off in Options.
- "Appear offline" now shows as **(Appear offline)** in the header, not "(Offline)".

## Finished the "temporary" bits
- **Sign-in progress:** "Signing in" with moving dots and a **Cancel** link. Errors appear in a soft panel under the button instead of loose red text.
- **Contact-list footer:** the sky wash from the sign-in screen, a presence dot (green when connected, amber while reconnecting, grey when offline) and "Connected to *server*".
- **Errors while signed in are visible now.** Things like "Could not remove the contact" used to go to the hidden sign-in screen. They now appear in the news bar for a few seconds.

## Skinned dialogs
- Every OK, Cancel, Add, Create and call button uses the Messenger button look: grey ring, banded face, blue hover, and a cyan glow on the default button. Check boxes use the sign-in check box face.
- The stock Windows "Delete this message?" box is replaced by a Messenger-style question box. **Remove contact**, **Block** and **Leave group** now ask before they act, so one misclick can't undo a friendship.
- Chat errors ("Message not sent", "Could not send file…") show as a small yellow note in the corner of the chat and clear themselves. Progress like "Sending…" shows in pale blue.
- Emoticon picker cells get a proper hover square.

## Bugs fixed
- **The toast slid the wrong way.** It slid down and then jumped up into place; now it rises smoothly.
- **New groups didn't appear.** A group created, or a chat started, while you were signed in never reached the contact list, and clicking its toast did nothing. Both work now.
- **The news bar covered the top of the contact list.** The list now moves down under the bar.
- **The "»" chevron in the chat menu split in two** on wide chat windows (every group chat). The strip is now cut at a different point.
- **The my-picture menu arrow stayed put when you resized a chat window.** It now follows the picture.
- Call events are now unhooked on sign-out, so signing out and back in no longer doubles up call handling.

## Found in the signed-in screenshot pass (December 15)
- **Long names ran under the menu arrows.** The name and personal-message arrows in the contact-list header were at fixed spots, so a name like "Ann (polish test)" had the arrow drawn over "(Available)". Both arrows now sit right after their text, and a name too long for the header ends in "...".
- **The status menu opened in the wrong place** once the arrow moved; it now always drops from the header's left edge, and it's placed correctly at 125% and 150% scaling too.
- **"(Offline)" in your own header after signing in again.** The header showed the status saved when you last signed out until you changed it. It now takes the status the server gives back when you connect.
- **Chat windows show the contact's personal message** under their name, as Messenger did.
- **Esc closes the emoticon picker.**
- **Your own lines in group chats say "*Your name* says:"**, as they do in one-to-one chats, instead of "You say:".
- The call window no longer blames "this Windows version" on Windows 10 and 11 when sound can't start; it says the sound and video couldn't start, with the reason.

## Calls
- Includes the call-reliability work: the call page (v2) and the call window. Ringing stops properly when the other side answers or declines, and the camera preview carries into the call.

## Under the hood
- The art build scripts were updated to match: `build-toast-plate.ps1` clears the old title, and `build-im-slices.ps1` cuts the strip at x = 400.
- Release build: 0 errors, 0 warnings. All 72 unit tests pass.
