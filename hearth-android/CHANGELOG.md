# Changelog

One entry per release. All dates are 2026.

## 1.29.0 (2 Jan)
- A chat loads its newest messages only, and more as you scroll up. Messages far from where you are reading are put away again, so a long chat opens as fast as a short one.
- Jumping to an old message or a search result goes straight there. The arrow brings you back to the newest message.
- Search in a chat looks through up to 10,000 messages, loaded or not.

## 1.28.2 (1 Jan)
- Messages show up sooner after their notification. When the live connection has died (after sleep or a change of network), Hearth notices, fetches the message and connects again.
- Opening a chat always brings its newest messages.
- The voice note is no longer in the attach drawer: it is the round button in the message box.

## 1.28.1 (30 Dec)
- The nudge is no longer in the attach drawer while its button is in the message box. If you turned that button off, the nudge stays in the drawer.

## 1.28.0 (30 Dec)
- A sticker or GIF you pick shows large first. Send sends it, Back returns to the list where you were.
- The green "In a call" in the chat list is easier to read.
- A tidy-up so every screen matches the Windows, Linux and web apps: search fields, check boxes, tabs, headings, call tiles, and file and voice bubbles.

## 1.27.0 (27 Dec)
- The icon is the dark one everywhere, in light mode too, and the butterfly sits in the middle of it.
- In the light theme the Hearth picture on the sign-in screen has a day sky, so it blends in.
- The light, dark and black themes have the colours of the new icon. The accents match its wings, and orange is new.
- A photo or video you take in a chat is saved to the phone's gallery before it is sent.

## 1.26.0 (26 Dec)
- Calls have their own encryption key, in chats without encryption too. It starts once the server and everyone's app are up to date.
- Encrypted video calls and screen sharing are lighter too on phones whose chip can't make VP8. If the others can't show the new video, the phone goes back to the old one by itself.
- Fixed: when someone ended a call for everyone, the phone could join it again by itself and stay in it alone.
- Fixed: music or a video that paused for a call starts again after it, and the speaker is let go when the call ends.
- Fixed: missing message notifications. During a call in its small floating window, and whenever Hearth was open on another screen, new messages in other chats gave none, so only the older ones stayed on the phone.
- Fixed: a call that ended or stopped ringing took that chat's message notifications away with it.
- Swiping a notification away clears its old messages for good, and coming back to an open chat clears its notification.

## 1.25.2 (26 Dec)
- Fixed: someone on a slow connection got no picture of a shared screen. Now they get a smaller one.
- Video calls and screen sharing in chats without encryption are lighter on phones whose chip can't make VP8, such as the Galaxy S23: the chip now makes the video instead of the processor.
- In a call, the app asks for other people's cameras only as large as they are drawn.
- Typing in a chat is smoother, and the call clock no longer redraws the whole call.
- Fixed: leaving the app from the screen before a call (Start call, Answer) left the camera and microphone running in the background. They stop now, and come back when you return.

## 1.25.1 (25 Dec)
- While someone sends a file, photo, video or voice note, or records one, the others in the chat see it where "is typing…" shows.
- Picking another screen sharing quality works right away, also while you are sharing.
- The icon has Hearth's sky behind the butterfly instead of white, and turns dark in dark mode.
- The butterfly sits in the middle of its icon.
- Fixed: people's cameras went off and on by themselves in calls. When your camera has to be sent another way, the new picture now runs before the old one stops. When someone's connection moves to another network or is repaired, their last picture and their place stay until it is back.
- Fixed: in a call with one other person your camera could switch the way it is sent again and again, and they lost your picture for a second or two each time.
- Call settings have a Noise cancelling switch. It was always on before, and still is unless you turn it off.

## 1.25.0 (25 Dec)
- Voice notes can be turned off in Settings. It counts for your account, on every device: the button stays Send, and nobody can send you one.
- While you share your screen, the share button lets you pick something else without ending the share.
- Doodles, HD and the other settings stay as you left them when a backup is restored.
- Drag files from another app onto a chat to send them (DeX, split screen, tablets). They open in the send screen first, and more can be dropped there.
- New app icon: a butterfly with four coloured wings, on the launcher, in the status bar and when you sign in.
- Calls have a Layout choice in the call settings, like on the computer: Grid shows everyone the same size, Focus one person large. It is remembered.
- Mute somebody in a call for yourself with the button on their picture. Before, it was only in the menu behind a long press.
- Photos look better: Standard sends them larger (2048 pixels) and with less compression, and the photo viewer shows them at the size of your screen, then in full when you zoom in.
- Screenshots stay sharp: with HD on they go as they are instead of being turned into a JPEG.
- Calls come back quickly when the phone goes from wifi to mobile data or the other way, with a sharp picture. If the line is gone for longer, the call keeps trying for ten minutes.
- On a slow connection your camera sends one clearer picture, where before it dropped to a small, blocky one.
- Sharing your screen on a slow connection stays smooth: while a video or a game is on it the picture gets smaller, where before only a few pictures a second got through.
- Fixed: a call could reconnect for no reason when the other person was muted.

## 1.24.0 (25 Dec)
- Send files up to 2 GB, in pieces.
- Sound files get their own player instead of showing up as voice notes.
- You can see your own screen share in a "Your screen" tile during a call.

## 1.23.0 (25 Dec)
- Nudge as often and as fast as you like: no more 3 second wait, and every one counts. A flood of them no longer slows the app down.
- Fixed a crash when the app is left while a backup runs and the backup ends, or you come back, in the same moment.
- The nudge button in the message box is just the face, without a circle around it.

## 1.22.1 (23 Dec)
- With a mouse, the wheel over the strip of pictures in the media viewer moves through them.

## 1.22.0 (22 Dec)
- Call settings are behind one button on the call screen. You can blur your background or replace it with a colour.
- Video fills the call screen by default.
- More video formats play and have thumbnails.
- Fixed: going back after a call could show an empty call screen.
- Fixed: a second nudge from the same person now raises the count on their own line.
- Fixed: the typing sound kept repeating.

## 1.21.0 (21 Dec)
- A new nudge icon, the same on Android, Windows and Linux.
- Photos can be edited before they go: crop, turn, flip and straighten, draw (pen, highlighter, arrow, box, circle), write words, and hide parts with pixels, blur or black. What is hidden or cropped off is not in the picture that is sent. The same on Windows and Linux.
- Videos can be trimmed and sent without their sound. On Windows and Linux a cut starts on a key frame and nothing is encoded again.
- Several photos, videos and files wait together in one full-screen view with a caption. A copied picture can be pasted into the message box.
- HD and Standard: shared photos and videos follow the setting too, and a video that can't be made smaller says so instead of quietly going at full size. Windows and Linux have HD and Standard for photos now; they always sent the original before.
- Backups restore by themselves: sign in with your password on a phone or a computer and your keys, settings, stickers and GIFs come back, so encrypted chats, shared media and voice messages open there too. One backup is shared by Android, Windows and Linux and kept in sync (Backup and encryption, on by default).
- Fixed: a phone that restored a backup could lose access to its encrypted chats after a restart.
- A line under the list says whether you are connected, as on the desktop, and shows a backup being restored, with Try again if that fails.
- The backup page shows a sync while it runs or when it fails, and a running backup with its progress and Cancel at the top.
- Message formatting, the same on Android, Windows and Linux: *bold*, _italic_, ~struck out~, `code`, headings, lists, quotes and named links. Text copied from a page or a document keeps its formatting when pasted.
- The message box scrolls when a long text is pasted or typed, and follows the cursor.
- Shared media is a browser: Photos and videos, Files and Voice, by month. Photos and videos open in one viewer (swipe, or tap in the strip along the bottom), PDFs and text files open in it too, and each can be saved or shown in the chat. Voice messages play in the list.
- Encrypted photos and files open and save properly from the chat.
- Your colour: an accent of your own from Appearance, with a Colour and a Strength slider or a colour code, previewed live (the same colours as the desktop app). A sheet on the phone, a card in DeX.
- About names the server's version as such.
- Drawers (emoji, GIFs, stickers, attach) grow up from the message box. The message box stays lit and in reach, and the chat stays still behind the drawer.
- Emoji look the same in the picker, the message box and the chat, and the same as on the desktop: the app brings its own set (Noto) and no longer uses the phone's (Android 10 and later).
- GIFs, stickers and emoji open and search faster: popular ones load ahead, and results already seen come back at once.

## 1.20.10 (21 Dec)
- The app is about a third of its old size (43.6 MB down to 12.7 MB): unused code and pictures are left out, it is built for 64-bit phones only, and the call engine is stored compressed.
- Group details: online members first (Available, Busy, Away), offline members under a foldable Offline line; the fold is remembered for every group.
- GIFs and stickers that won't load are tried once more, then left out of the drawer instead of showing as empty tiles.
- Wallpaper dimming is a slider (0 to 70%) instead of − and + buttons.
- Pinned messages keep a history: a pin banner you close stays closed, and old pins can be cleared one by one or all at once.

## 1.20.9 (21 Dec)
- Fixed a crash during calls on a poor connection: each video picture's graphics memory is now handed back when the picture goes, so the phone no longer runs out of it.

## 1.20.8 (20 Dec)
- Call voices play with less delay. The phone no longer lets its voice buffer grow to a second when Wi-Fi hands packets over in clumps: it holds back at most half a second and catches up quickly, playback uses the fast low-latency audio path, and Wi-Fi stays out of power-save while a call is up.
- Other people's cameras show up sooner when you join: the small picture comes first and the full one follows a moment later.

## 1.20.7 (20 Dec)
- Show on a pinned message works again when the message is older than what is loaded: the chat fetches back to it, scrolls there and lights it up. The same goes for "Show original" on a reply and for search hits.

## 1.20.6 (20 Dec)
- Beside the search bar: Add a contact, New group and a menu (Appearance, About, Sign out), the same as the desktop app. The Contacts tab's "Add +" moved into those buttons.
- One name everywhere: notifications, the connection notification's channel, calls, backups, updates and About all say Hearth.

## 1.20.5 (20 Dec)
- Automatic Away: after 20 minutes without a touch or key in the app you show as Away, and as Available again the moment you use it (a call counts as using it). Busy, Away and Appear offline chosen by hand stay as they are. Needs server 1.4.0.

## 1.20.4 (20 Dec)
- Chat list menu: "Delete chat" on one-to-one chats (gone from your list and its history hidden for you only; needs server 1.3.3), "Leave group" on groups. Both ask first.
- Contacts: Available, Busy, Away, Offline and Requests fold and unfold with a tap on their heading, remembered between launches.
- Read ticks: ✓ and ✓✓ are one drawn mark, the two ticks tight together, the same shape as the desktop app.
- Leaving the app from the chat list takes two Backs (or swipes) in a row.
- When the server ends the session, the app goes back to the sign-in screen and says so there.

## 1.20.3 (20 Dec)
- The app icon's flame is orange (flat, #F2781E), matching the desktop app.
- Chats, Contacts and Settings tabs moved up into the sky header under the search bar, the same as the desktop app.
- Samsung DeX and desktop windows: each chat opens in a window of its own beside the contact list, like the desktop app. No more side-by-side panes on big screens.
- With a mouse: rows and buttons light up under the pointer, and a right-click opens the menu at the pointer.
- Keyboard: Ctrl+F searches the open chat, Esc leaves the search; Ctrl+1/2/3 switch tabs, Ctrl+N starts a chat.

## 1.20.2 (20 Dec)
- The app's own message chime and ringtone play again. Since 1.20.0 notifications pointed at the wrong file and made no sound (and in 1.19 the two were swapped with the typing sound). Changes made to the Messages or Calls notification settings in Android need setting again.
- Updates now come from the Hearth Live Messenger repository (github.com/modnite/hearth-live-messenger), where the Android app now lives.
- The status bar and notification icon is the Hearth fireplace, on Hearth blue in the notification shade.
- Recording a voice note happens inside the message box: a bin to throw it away, a red dot with the time, bars that move with your voice, and the round button to send it.

## 1.20.1 (20 Dec)
- New message box: emoji on the left and a paperclip for Attach inside the box, and a round button inside it that records a voice note while the box is empty and sends once you type. The row of Emoji, Attach and Mic under the box is gone.
- With the emoji drawer open, the emoji button shows a keyboard to go back to typing.
- The attach drawer is tall enough to show everything without scrolling, and the emoji, GIF and sticker drawer opens at the same height.

## 1.20.0 (20 Dec)
This is now the Hearth Live Messenger Android client. Everything from the 1.20.0 test builds:
- Every screen redrawn in the Hearth design: sky-band headers, framed tiles, glossy bubbles, plain settings rows, one set of Hearth buttons, fields, switches, dialogs and drawers throughout. Skins are gone. New app icon (the hearth).
- Appearance: Light, Dark and Black, with an accent colour that retints the whole app.
- One Call button: every call is a video call where the camera can be off. "Join with camera off" or "Join call" before joining.
- A call stays open while anyone is in it, so the other person can leave and rejoin. It ends only when nobody is left.
- Calls survive network loss: "Reconnecting…" shows, the call rejoins by itself when the network is back, and gives up after 60 s.
- Fixed a freeze when a video call dropped with the camera on.
- Emoji, GIFs and Stickers share one drawer under the message box, with search.
- Phones on their side use the whole width and keep clear of the camera hole; DeX and resizable windows get two and three panes.
- Sharing into Hearth asks "Send to …?" before sending. Video viewer, voice notes, update, backup and restore dialogs use the Hearth look.

## 1.20.0-beta24 (20 Dec, test build, not released)
- A one-to-one call no longer ends by itself when the other person leaves: it stays open until you leave, so they can rejoin (calls end only when nobody is in them).

## 1.20.0-beta23 (20 Dec, test build, not released)
- Leaving a call tells the server after the media room is left (and once more 1.5 s later), so the other person stops seeing you in the call within seconds instead of 20.

## 1.20.0-beta22 (20 Dec, test build, not released)
- When the network comes back, the live chat connection is renewed at once (it used to sit on a dead socket until it timed out).
- Joining or leaving a call is sent again on every new connection, so one lost in an outage still reaches the server: no leftover "In a call: You" after a call that rejoined.

## 1.20.0-beta21 (20 Dec, test build, not released)
- Leaving a call takes you out of the chat's call banner at once (no leftover "In a call: You" / Switch).
- While a call reconnects, nobody is shown as muted or camera off; "Reconnecting…" no longer flashes as a call starts.

## 1.20.0-beta20 (20 Dec, test build, not released)
- When the call engine gives up during an outage, the call keeps trying: it rejoins as soon as the network is back, for up to 60 s in all.

## 1.20.0-beta19 (20 Dec, test build, not released)
- A call notices a lost connection even when LiveKit doesn't: no network on the phone, or nothing arriving from the other side for 6 s, shows "Reconnecting…".
- If it is still lost 15 s later with the network back, the app leaves and rejoins the call by itself with a fresh token (mic and camera as they were). After 60 s in all the call ends.

## 1.20.0-beta18 (20 Dec, test build, not released)
- While a call reconnects, the other person stays on the call screen and floating card (as their picture) and your own tile keeps its camera state.

## 1.20.0-beta17 (20 Dec, test build, not released)
- Calls survive a short network loss: a one-to-one call no longer hangs up while your own connection is reconnecting (LiveKit briefly reports everyone as gone).
- While the connection is coming back, the call screen, strip and card say "Reconnecting…"; after 45 s without a connection the call ends instead of looking alive.
- The dark opening screen is Hearth navy, not black.

## 1.20.0-beta16 (20 Dec, test build, not released)
- Same as beta15 with the pale-sky icon che picked (beta15 went out with the night-navy draft).

## 1.20.0-beta15 (20 Dec, test build, not released)
- New app icon: the Hearth fireplace (navy arch on its hearthstone, flame cut out) on pale sky, in the same flat style as the bubble before it; themed icon too. The opening screen uses Hearth's surface colours.

## 1.20.0-beta14 (20 Dec, test build, not released)
- Fixed: the app froze when your connection to a video call dropped with your camera on (the camera was stopped twice and the second stop waited forever).
- The floating call card shows the other person's framed picture with one letter, and never your own picture.
- A chat in a call just says "In a call"; call times read 1:55 everywhere.

## 1.20.0-beta13 (20 Dec, test build, not released)
- Send to asks before sending, so a wrong tap can't send to the wrong chat.
- Shared in this chat switches with Hearth chips instead of the tall tab box.
- Voice messages show their length before they play, and incoming ones use the accent colour for the bar and speed.
- The call strip and the floating call picture use Hearth's call colours and buttons; the strip shows the time instead of "Tap to return".

## 1.20.0-beta12 (20 Dec, test build, not released)
- The sticker search sits in the same place and size as the emoji and GIF search; the sticker shelf below it has no tinted band.
- GIFs > Saved keeps the search pill (typing there searches GIFs), so nothing jumps between tabs.
- A sticker search that finds nothing says so.
- Switching between Attach and the emoji drawers no longer fades through an empty drawer.

## 1.20.0-beta11 (20 Dec, test build, not released)
- The last old-look screens use Hearth parts: the update dialog, the backup strip and restore dialogs, the backup place form, Send to (sharing from other apps), Shared in this chat, voice messages, and the picture and video viewers.
- Videos play with Hearth's own controls (play/pause, seek bar, times) instead of the stock player's.
- One Hearth progress bar everywhere (updates, backups, restores).

## 1.20.0-beta10 (20 Dec, test build, not released)
- One search pill in the emoji, GIF and sticker drawers, laid out the same way; the GIF drawer's sources are Hearth chips.
- The Stickers button is gone from the message box, and GIFs and Stickers from the attach drawer: the emoji button opens all three. The KLIPY shelf inside Stickers is gone too.
- Loading, errors and empty places in the drawers use the Hearth spinner, Try again pill and soft words.

## 1.20.0-beta9 (20 Dec, test build, not released)
- Drawers move smoothly: opening grows the drawer up from the message box, switching between attach, emoji, GIFs and stickers cross-fades while the height eases to the new drawer, and tabs slide in from their side.
- Everything above the message box dims while a drawer is open; a tap there closes it.
- Landscape: the pinned strip steps aside while a drawer is open, and the attach drawer scrolls when it is shorter than its buttons.

## 1.20.0-beta8 (20 Dec, test build, not released)
- Dragging a drawer down brings the message box down with it, with no gap opening between them.
- The sticker drawer shows the drawer's own gradient behind the stickers, not a white box, and empty Recent and Favourites say so.
- Compact also tightens the contact rows and the Settings tab header.

## 1.20.0-beta7 (20 Dec, test build, not released)
- Every drawer is the same kind: emoji, GIFs, stickers and attach sit under the message box, which rises above them, with the same soft gradient blending into it. Nothing is dimmed, and a tap above any drawer closes it.
- Sticker packs: everything you can add, Hearth's and Signal's, is in one "Add packs" section under one search. A server without sticker packs says so.
- Compact density now tightens the whole app: a shorter chat header with a smaller picture, closer messages and slimmer bubbles, a shorter home header, smaller chat rows and contact rows, settings rows and title bars.

## 1.20.0-beta6 (20 Dec, test build, not released)
- Fixed the white screen that needed a force close: two quick Backs (taps on the Back arrow, or a tap and a swipe) closed the main screen too. Back now stops at the main screen.
- The attach sheet looks like the emoji, GIF and sticker drawer, and a tap above any drawer closes it.
- Sticker packs are one list: your Hearth and Signal packs together, more packs, then Signal search. The page scrolls to the bottom.
- Buttons and words answer a press with a soft glow of the accent colour in place of the grey ripple.

## 1.20.0-beta5 (19 Dec, test build, not released)
- Links and names in your own bubbles use the bubble's text colour, so they stay readable with any accent.
- The attach sheet dims the whole screen, the strip behind the status bar too.
- Reset to Hearth defaults leaves the wallpaper doodles on, as a fresh install has them.

## 1.20.0-beta4 (19 Dec, test build, not released)
- Appearance works on the new screens: Light, Dark and Black themes, the accent colour and "Use phone colours" now colour the headers, bubbles, buttons, tabs and lists together, in the Hearth look.
- "Name says:" lines, framed picture tiles and Compact density take effect. With tiles off, pictures are plain with a small status square.
- Names, dates and notices on a photo or dimmed wallpaper get a soft backing so they stay readable.
- Reset to Hearth defaults also resets the theme, phone colours and wallpaper.

## 1.20.0-beta3 (19 Dec, test build, not released)
- The microphone bar before joining a call moves with your voice. It never did: before the call connects there was no sound to measure, so the screen now listens on its own until you join.

## 1.20.0-beta2 (19 Dec, test build, not released)
- Nudge, Call and More in a chat's header have finger-sized tap areas, and only the picture and name open the details. A tap a little off a word used to open the details instead.
- The attach sheet and the emoji, GIF and sticker drawer slide in, follow the finger when dragged down, close when let go far enough, and spring back otherwise.

## 1.20.0-beta1 (19 Dec, test build, not released)
- This is now the Hearth Live Messenger Android client: every screen is redrawn in the Hearth design (sky-band headers, framed tiles, glossy bubbles, plain settings rows). Skins are gone; the Hearth look is the only look.
- One Call button: every call is a video call where the camera can be off. Before joining, "Join with camera off" or "Join call". One-to-one calls end when the other person hangs up.
- Phones on their side use the whole width with one-row headers, and keep words and buttons clear of the camera hole. Sign-in, the pre-call screen and the message menu have their own sideways layouts.
- DeX and desktop windows: chat list and chat side by side from 840 dp, chat details as a third pane from 1200 dp. Right-click opens menus, and there are keyboard shortcuts (Esc, Ctrl+N, Ctrl+1/2/3, Ctrl+I).
- Emoji picker sorted into Unicode's own categories (Emoji 18.0), with a category strip.
- Sticker packs kept on the Hearth server (hearth-server 1.3.0 and later), animated stickers play, stickers stand on their own without a bubble.

## 1.19.1 (19 Dec)
- Backups with pictures and files included run every time. Only the first one after Hearth Live Messenger started used to run; later ones, the scheduled ones too, waited for it for ever without a word.
- A picture or file that cannot be saved to one place no longer stops the backup to the other places.
- A backup that had to wait for Wi-Fi can run as a foreground job on Android 14 and later, so Android does not cut it short.

## 1.17.0 (15 Dec)
- The Hearth look now follows the design boards screen by screen. Chats and Contacts open with your tile, status menu, personal message, a search pill and a yellow strip for the connection or waiting requests. Contacts has the compact buddy list, requests with Accept and Ignore, and your friend code with Copy and New code.
- A conversation has the large framed tile, the name with its status, the encryption line, and Nudge, Voice and Video written out. The message box has a toolbar with Sticker, Attach, Mic and a Send pill. Attach opens a sheet of eight tiles and the HD or Standard choice.
- Picking a message shows "1 selected" with Reply, Forward and Delete, and a list under it: pin, edit, copy, read aloud, who has read it, delete for everyone.
- Sign-in reads the server first and shows what it offers. Settings starts with your profile and Edit profile, and every settings page has the sky bar. Appearance has Hearth and Classic skin cards, compact or roomy rows, and skins can be exported and imported as text.
- On a phone held on its side the list and the open chat sit side by side with a rail of tabs; from 1000 dp a third pane shows the group's details. Call screens use the dark-blue ringing look.

## 1.16.0 (15 Dec)
- Hearth Live Messenger has skins. Hybrid is the new default look: a sky-blue header with your own picture and status under it, framed square picture tiles with a ring in the person's status colour, glossy bubbles with a tail, and a "name says:" line above each run of messages. The original Hearth Live Messenger look is one tap away under Settings, Appearance, Skin.
- The People tab is called Contacts in Hybrid and lists people by how they are right now: Available, Busy, Away, Offline.
- The "name says:" lines and the framed tiles can each be switched on or off on their own. A choice you make always wins over the skin, and "Follow the skin again" puts the skin's own setting back.
- Accent colour has a "Skin default" choice that follows the skin; the chat header shows the other person's status and personal message.

## 1.15.0 (30 Nov)
- A chat can be read aloud. Turn it on in Settings and each incoming message is spoken through the phone's own voice, introduced by who sent it.
- A message that arrives while one is being spoken waits its turn instead of cutting in: the sentence in progress finishes first, then the queue follows in order.

## 1.14.0 (30 Nov)
- Sending a file no longer shoves the chat around: the progress bar sits above the conversation, in the same place the in-app backup tracker uses, instead of appearing as a row inside the list.
- The chat follows new messages only while you are at the bottom. Scrolling up pauses it, so a message, a nudge or a transfer cannot drag the list out from under you; coming back — by hand or with the Latest button — starts following again.

## 1.13.0 (29 Nov)
- A chat can notify you about everything, only when someone names you, or nothing at all. It is a standing choice, unlike a mute, which is a duration that ends by itself. It applies to the sound, the notice and the nudge, and it sits under the mute row in chat details.
- The rule that decides whether a message reaches you is now one function rather than five comparisons, so a chat set to nothing is silent everywhere, and a sealed chat counts an unreadable body as a mention instead of swallowing it.

## 1.12.0 (29 Nov)
- A chat can be muted for an hour, eight hours, a week, or until you turn it off. A muted chat sends no notification and makes no sound while its unread count still counts, and its row shows a speaker-off icon.
- A group's maker can hand the group to another member from the member's row. Whoever holds the group is the one who can remove people; leaving still hands it on automatically.

## 1.11.2 (29 Nov)
- An upload shows as a bar in the chat, where the message will land, not above the message box.

## 1.11.1 (29 Nov)
- The upload bar moves with the transfer. In 1.11.0 the whole file was counted in one step at the end, so the bar stayed empty and then jumped to Finishing… (found and fixed by bagent, measured on a phone).

## 1.11.0 (28 Nov)
- Sending a file, picture, video or voice note shows a bar above the message box filled by the bytes sent, with "12 MB of 40 MB". When every byte is out the bar stays full and says Finishing… until the server has it.
- Opening a file and loading a sealed video show the same bar on the file or video while it downloads.
- The bar is a track and a fill from the left: no Material control, no dot at the end, nothing drawn at nought percent.

## 1.10.2 (28 Nov)
- A video that cannot be played says so instead of showing a black screen, and a video paused because a call or another app holds the sound says that too. Both are logged.

## 1.10.1 (28 Nov)
- Every message and upload carries a random id (clientId). The server stores it and answers a repeat with the message it already has, so a send that the network layer retries after a lost reply never posts twice.

## 1.10.0 (5 Nov)
- In-app floating calls match the web card: fitted picture, title and timer, mute, return and hang-up controls. Camera-off calls remain available. Drag position is retained.
- Fit is the default for all participant pictures; Fill remains an explicit choice.
- External PiP uses matching microphone, muted microphone and hang-up vector icons instead of mismatched legacy system artwork.

## 1.9.0 (3 Nov)
- First launch offers theme and accent choices with a live preview and an optional Skip. Existing installations keep their preferences.
- Your speaking indicator follows the existing local microphone capture samples, with a 250 ms release hold and immediate mute gating, instead of depending on server speaking reports. No audio is retained.
- Restore one-to-one label layout: speaking borders are independent from the group-name-label flag.

## 1.8.1 (3 Nov)
- Restore speaking borders in one-to-one and shared-screen layouts.
- Each call room owns its Android audio handler; old-room callbacks cannot modify a rejoin.
- Repair only sustained receive stalls during remote speech, with a six-second grace, thirty-second cooldown and two-attempt limit per publication. Preserve local mute choices.
- Start the call foreground service before connection work for background audio lifecycle compliance, including Android 17.

## 1.8.0 (3 Nov)
- Call attempts cancel when ended; failed rooms are released before retrying. Microphone startup and mute failures are shown instead of reporting success. Missing remote audio subscriptions are checked throughout the call.
- Screen sharing keeps all participants in a scrolling strip and lets you choose between remote shares; group grids use fewer, larger columns.
- Backup progress uses the same continuous fill as update downloads, without a gap or end marker.

## 1.7.2 (2 Nov)
- The list pane beside a chat (chats, settings) is narrower: 320 dp, down from 360, on tablets, foldables and wide windows.

## 1.7.1 (2 Nov)
- Settings sit in two columns only when the settings page itself is wide, not whenever the phone is on its side. Beside a chat (a tablet, a foldable or a freeform window) the page is narrow and two columns made every row wrap a word to a line; it is now one column there.
- The backup notification shows real progress: a bar that fills and a percentage when a step is counting ("Reading Kitchen (3 of 12)"), and the whole step text instead of one cut-off line. The strip in the app and the backup page show the same bar. Steps with no count keep the moving bar.

## 1.7.0 (2 Nov)
- Share screen asks how to send it first: Gaming (60 frames a second), Everyday (30) or Sharp text (15). The choice is remembered and sets the frame rate and bitrate of the share. Gaming is the old fixed setting; the others use less of the network.
- The About page links to the web app's repository, now public.

## 1.6.1 (1 Nov)
- Joining or answering a call starts with the camera the way you left it last time. Before, it was always off in the preview unless the call began as a video call.
- The speaker or earpiece you last used is applied for real when a call connects. The button remembered it but the audio layer could still put the sound on its own choice while the call was starting, so it had to be pressed twice. The route is now asked for again as the call settles.

## 1.6.0 (1 Nov)
- About Hearth Live Messenger (Settings, About): this app's version, the server's name and version, the update check, and links to the source of the Android app, the desktop app and the server.

## 1.5.1 (1 Nov)
- The Mute button of the call notification: on Samsung's dark theme the button is a white pill and its label was white too. In dark mode the label is now dark. Seen on a Galaxy S23; not yet confirmed after this change.

## 1.5.0 (1 Nov)
- Servers with mirrors: when the server stops answering the app moves to the mirror that has taken over, keeps you signed in, and moves back by itself when the main server is serving again. Nothing to set up; the server tells the app about its mirrors.
- A low battery warning from someone else in a call fades after a few seconds and has a close button, like your own does.

## 1.4.2 (1 Nov)
- The call notification no longer sets its own accent colour. In One UI dark mode the Mute button text took that colour and could not be read; the buttons now use the system's own text colour in light and dark.

## 1.4.1 (1 Nov)
- Group calls: the fit/fill button now follows what the tiles show. Before, with pictures fitting by themselves the first press changed nothing visible, and a quick second press acted on a stale value, so it felt fiddly. It now flips what you see at once, every press.

## 1.4.0 (1 Nov)
- The ongoing call notification is the standard call notification: tap it to return to the call, End call and Mute (it says Unmute while you are muted) on it. From Android 12 it is drawn in the system call style.
- Echo cancelling is on from the start on the Pixel 3 family (Pixel 3, 3 XL, 3a, 3a XL), whose own echo cancelling does badly on speakerphone: the other person on the call heard themselves. Settings, Extra echo cancelling can still switch it either way.
- Calls sideways: the buttons at the right edge are bigger (40dp, up from 38dp) and further apart, so they are not missed. The camera flip button on a big picture sits clear of them.
- Fit and fill: the button on a big picture has a 48dp touch area, acts on what is shown at that moment (so a quick second press is never ignored) and no longer makes every call tile lay itself out again each time the call state changes.

## 1.3.0 (1 Nov)
- Mentions: typing @ in a group lists its members above the message box, narrows as you type, and puts in the name when you pick one. An @ inside an email address does not open the list. A name after @ in a message is highlighted, and yours stands out more. The web app does the same.
- Shared pictures, files and voice: Chat details have a new row that opens everything shared in the chat, newest first. Pictures and videos in a grid by month, files and voice messages in a list, older ones on request.
- The sign-in screen shows the speech bubble and flame on its own in the accent colour, no circle around it.

## 1.2.0 (31 Oct)
- Spacing matches the web app: section headings, settings rows, people rows and the archived row use the same sizes in both.
- This release rolls up the interface round: the new wallpaper model, regrouped settings and the sideways fixes from 1.1.7. From here the last number is for small fixes and the middle number for features, improvements and major fixes.

## 1.1.7 (31 Oct)
- Wallpapers work like the big messengers: a flat colour that follows the theme and accent, a switch for doodles, and a dimming slider. "Accent colour" washes the flat colour. A photo can still be used. Earlier choices carry over.
- The doodles are now 84 large icons and 28 small shapes, placed off any grid, with no icon near a copy of itself. The same picture as the web app.
- Settings are regrouped (Preferences, Account and security, About) with section headings, shorter wording, and two columns sideways. Sounds in chats moved to Notifications and sounds, crash reports to About.
- Sideways, the bottom bar's highlight no longer touches the top edge.

## 1.1.6 (31 Oct)
- The default wallpaper is a dense scatter in the way of the big messengers: 34 larger outline icons (camera, cup, headphones, umbrella, paw, gift and more) with small dots, rings and sparkles filling every gap. The same picture as on the web.

## 1.1.5 (31 Oct)
- The default wallpaper is jumbled and full: shapes sit off any grid, at different sizes, turned every way, with no empty patches. It is the same scatter as on the web.

## 1.1.4 (31 Oct)
- Spelling suggestions stay on screen. The strip above the message box keeps the mistake it is on until you fix or ignore it, instead of vanishing when the cursor moves. It shows the word, how many mistakes there are (tap it for the next one), up to five suggestions, and Ignore for words you want left alone.
- The squiggle under a mistake is an even zigzag, drawn at the foot of the line below the letters.
- Test spell checking has a clearer window: the verdict, the sample with the mistakes marked, each mistake with its suggestions, and which checker answered.

## 1.1.3 (31 Oct)
- The wallpaper shapes are drawn as clean single strokes: the flower, asterisk, bolt, speech bubble and leaf no longer overlap themselves.

## 1.1.2 (31 Oct)
- Chat bubbles have the same shape as in the web app: round all the way, with the corner towards the sender tightened.
- More room between bubbles, a little inside a run and more between runs.
- The doodle wallpaper is bolder and closer together, with sixteen different shapes instead of seven.
- The backup key window is shorter: the key in its own box, what the key ID is for, and one line about keeping it private.

## 1.1.1 (30 Oct)
- Samsung front cameras deliver an already flipped picture. Others saw you mirrored (writing backwards) and your own preview looked wrong. The picture is now flipped once before it is sent, so others see you as you are (writing reads the right way round). Settings, Chats and calls, Flip front camera for others is on by default for Samsung.
- Mirror my own picture (Settings, Chats and calls): on by default, you see yourself like in a mirror. Switch it off to see the picture as others see it.
- The restore offer after the first sign-in has shorter text and its buttons are always visible, also in landscape.

## 1.1.0 (30 Oct)
- Low battery in calls: a warning at 20, 15, 10 and 5 percent (notification and banner, plug in and use a fast charger), and the others in the call are told. Switch under Notifications and sounds.
- Crash reports are sent to your Hearth server at the next start. Switch under Chats and calls.
- Settings, Chats and calls, Test spell checking: shows the spell checker in use and what it marks in a sample.
- Backup Reader packages for Windows, macOS and Linux are attached to the releases again.

## 1.0.0 (30 Oct)
- The update notification switch moved under Notifications and sounds.

## 0.9 (30 Oct)
- 0.9.9: the flame is back inside the chat bubble icon.
- 0.9.8: the message box turns the keyboard's autocorrect off. Spell checking asks word by word when the sentence check returns nothing.
- 0.9.7: the update check runs every hour.
- 0.9.6: spell checking in the message box.
- 0.9.5: a notification when an update is available.
- 0.9.4: add and remove people in groups, rename groups, search boxes keep their text and keyboard.
- 0.9.3: Create an account is always on the sign-in screen.
- 0.9.2: Back up now always makes a complete backup.
- 0.9.1: chat history is included in backups unless switched off.
- 0.9.0: S3, FTP and SFTP places. Restore offer on the first sign-in.

## 0.8 (30 Oct)
- 0.8.3: backup and restore progress is always visible.
- 0.8.2: backups run as a foreground job that only Cancel stops. Restores continue when you leave the page.
- 0.8.1: settings pages scroll above the keyboard. Dialog fields scroll into view.
- 0.8.0: change username and password, friend codes, friend requests with accept, reject and block.

## 0.7 (30 Oct)
- Join without an invite code when the server is open. Optional two-step sign-in.

## 0.6 (30 Oct)
- The backup key is kept under your account password (Argon2id). Backup Reader signs in with the password.

## 0.5 (29 Oct)
- Smaller, faster backups. Plain update progress bar.

## 0.4 (29 Oct)
- Backups sealed with an account key. Time of day for automatic backups. Desktop Backup Reader. Chat wallpapers. New icon.
- 0.4.1 and 0.4.2: message box icon centring, backup time chosen by hour with AM or PM.

## 0.3 (26 to 29 Oct)
- GIF and sticker search, full-screen viewers, keyless sources (Signal packs, anime reactions).
- Calls: screen stays on, picture fit and fill, floating window, software echo cancelling, who is muted, mute for me, double tap to swap pictures.
- Nudges: counted lines, floating button, loud during calls.
- Reactions on stickers, GIFs, pictures, videos and files.
- Call and nudge buttons in the top bar, emoji, GIF and sticker drawer with suggestions, recent emoji tab.

## 0.2 (26 Oct)
- Video playback, in-app camera, stickers and GIFs, group pictures, backups to many places with a schedule and restore.

## 0.1 (26 Oct)
- First release: chats, calls, E2EE, notifications, in-app updates.
- 0.1.1: Telecom call stays registered, nudge and hangup sounds, localhost through VPNs.
- 0.1.2: updates download through GitHub's redirect.
