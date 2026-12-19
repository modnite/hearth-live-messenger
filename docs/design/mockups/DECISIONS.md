# Design decisions: Hearth / Ember redesign

Summarised from the Claude Code session "Hearth/Ember UI redesign mockups" (15–16 December 2026) and the boards in this folder. Quotes are che's own words. Status is as that session left it, plus a look at the local clones on 19 December; later work in other threads is not covered.

## The short version

- The v2 boards are the default look for both apps, and the spec to build to.
- Mobile uses the **Hybrid** theme: Windows Live Messenger's frame around a modern bubble chat. The boards label this skin "Hearth"; the Ember code calls it "Hybrid".
- Existing Hearth and Ember screens are not a visual reference. Only their features and backend behaviour carry over.
- No explanatory text in the UI.

## What che asked for

| Topic | In che's words |
| --- | --- |
| Scope | "make a parity-complete application"; "Do not try to recreate the UI assets" |
| Skins | Ember should be able to "look and feel almost entirely like other messaging applications" |
| Settings | "We don't hide options or customization, We encourage it"; "No settings should conflict with the backend parameters." |
| Phones | Portrait and landscape, using the iPhone 13 and Galaxy S23 families as the size reference |
| Direction | "variant 1's faithfulness and variant 2's modern touches to the chat experience" |
| Desktop | "The desktop client mockups are absolutely perfect." (said of v1; v2 keeps that look and adds features) |
| Mobile | "the hybrid theme is definitely the way to go" |
| v2 | "These have to be the default looks." |
| Parity | HLM "may need to be brought up to parity with ember. Ember is the more feature complete of the two." |
| Fidelity | "let the mockups dictate the output, not hearth and ember's existing interfaces" |
| Landscape | "don't forget landscape optimization based on the criteria I gave you" |

## What che rejected

- **Descriptive text:** "I hate unneccessary descriptive text." The yellow-highlighted subtext on the boards is not wanted in the apps. The session took this as: labels only, no hint paragraphs or notes describing a setting.
- **Messages that can't be dismissed:** "there needs to be a way to clear those popup messages", such as "Connected to call.cdsrv.com". Mobile board 1 still draws that banner; don't build it as drawn.
- **Loose matches:** an early Android build was "still highly inaccurate compared to the mockups".
- **Partial delivery:** no "not done" lists in place of finished work.

## Look

**Colours**

| Use | Value |
| --- | --- |
| Accent / sky | `#349CCD` |
| Mobile header wash | `#349CCD` → `#8FD0EE` → `#E8F5FB` → white |
| Title bars on sub-pages | `#49A9D6` → `#2F93C4` |
| Text / section titles / links | `#333` / `#355A88` / `#0066CC` |
| Typing and nudge lines | `#2F6FA6` |
| Outgoing bubble | `#A6E0F7` → `#5DB6DF`, border `#4DA6D0`, text `#06324A` |
| Incoming bubble | white, border `#CFE3EF` |
| Selected row | `#F7FCFE` → `#D6F0FD`, outline `#9ADFFE` |
| Picture tile ring | `#4CC04C` online, `#C5CCD2` offline |

**Font:** Segoe UI, falling back to the system font. Body text 14 px on mobile, section titles 16 px.

**Art:** redrawn, never copied from the original client. Coloured squares on the boards stand in for pictures, and short words in tiles ("Pic", "Cam", "Bell") stand in for icons. No third-party logos.

**Kept from Windows Live Messenger:** sky header, square framed picture tiles, 10 px presence squares, presence-grouped contacts, "name says:" lines, the nudge rule line, the typing line, "Last message received at…", and word toolbars.

**Modern parts:** bubbles with a small tail, reply quote bars, reaction chips, pill composer, glossy Send button, 36–52 dp touch rows, bottom sheets.

## Skins

- A skin sets layout, colours, shapes and assets. It only supplies defaults: anything the user sets wins.
- Switching skin does not change a chosen accent, theme or wallpaper. "Follow the skin again" clears the user's overrides.
- Controls live in Appearance: skin, theme, accent, "name says:" lines, framed tiles, density, wallpaper, import and export.
- The same tokens apply to mobile and desktop.

## Mobile, screen by screen

| Screen | Decision |
| --- | --- |
| Tabs | Chats, Contacts, Settings. Text-only pill bar |
| Chats | Sky header with own tile, status and personal message; search pill; 52 dp-class rows; rounded-square New chat button; Archived link |
| Contacts | Compact buddy list grouped by presence, inline Accept / Ignore, friend code at the bottom |
| Direct chat | Tall header with large tile, name and status, encryption line; Nudge · Voice · Video as words |
| Composer | Pill input on top; emoji, Sticker, Attach, Mic and Send beneath |
| Attach | Bottom sheet, 4-column grid, HD / Standard choice and caption |
| Message actions | "1 selected" bar with Reply · Forward · Delete, reaction bar, action list |
| Group details | Maker controls, shared media, mute, notify level, invite link, archive, leave |
| Settings | Profile block with Edit profile, then Ember's real row names and grouping |
| Sign-in | Framed tile, "Sign in" heading, fields in a white card, separate "New here?" card. Two-step code only when the server asks |
| Landscape | From about 740 dp: side rail instead of tabs, list pane plus chat |
| Wide | From 1000 dp: rail, list, chat and details |

List pane width in landscape: S23 260, iPhone 13 mini 280, iPhone 13/13 Pro and S23+ 300, iPhone 13 Pro Max and S23 Ultra 320. The S23+ and S23 Ultra sizes on the board are estimates to confirm on hardware.

## Desktop, window by window

| Window | Decision |
| --- | --- |
| Contact list (310 × 700) | Favorites, Groups, presence sections, Requests; Contacts / Rooms / Calls / Archive strip; connection footer |
| 1:1 chat (485 × 520) | Word menu bar, sky band with large tile, encryption line, bubbles, pill composer |
| Group chat (528 × 519) | Members in a left column with maker marker and group actions; pinned line; @mentions |
| Menus and toast | Status menu including Appear offline, tray menu, sky toast |
| Options | Searchable, nine areas: Personal, Account & security, Privacy & contacts, Messages, Notifications & sounds, Files & backup, Calls, Appearance & skins, Server |
| Add / New group | Username or friend code; encryption chosen at creation and fixed afterwards |
| Call window | Mute, Camera, Share, Tile / Focus, Devices, red Leave |

## Backend rules the UI must respect

- Read `/api/server/info` first. Hide calls, backups and two-step when the server lacks them; registration is open or invite-only.
- 200 MB per file and one file per message; 16,000 characters per message; 160-character status; 4 MiB profile picture; 8 MiB wallpaper.
- Any member can rename a group or add their own contacts. Only the maker can remove people or hand the group over.
- Mute and notify level are stored **by the server, per chat**. The first v2 boards had this wrong; v2.1 fixed it.
- Archive is per person. Encrypted chats are searched on the device only.
- Settings the server never stores (auto-away, in-chat sounds, download folder) are tagged "this device" on the boards.

## Where the build got to

- **Ember Android:** 1.16.0, 1.17.0 and 1.18.0 were released with the Hybrid skin as default.
- **HLM Windows:** 1.3.0 was released with encryption, backups, Options and the new contact list.
- **HLM round 2:** chat windows, dialogs, call window, tray, skins and registration are on branch `parity-round2` (`177c7f8`). It is pushed but not merged and has no pull request.

## Unfinished when the session stopped

It hit its usage limit on 16 December, partway through these:

1. **HLM Linux and Android parity.** Both helper agents were cut off. Their partial, unreviewed work is uncommitted in `C:\Users\c\src\hearth-live-messenger` on nigg10.
2. **Ember sign-in edit.** A small uncommitted change to `LoginScreen.kt` is in `C:\Users\c\src\ember-android`.
3. **Ember screens not yet compared with the boards:** calls, restore, first look, new chat/group, emoji panel and dark mode.
4. **Ember landscape:** the New chat button could overlap the last row in a short list, and the iPhone 13 and S23 sizes were not each checked.
5. **Ember 1.18.0 signature:** not verified with `apksigner` at release.

## Open questions

- How much text counts as "unnecessary"? The boards still carry limits and hints beside controls, and che's rule came after they were drawn. Where they conflict, follow che's rule.
- The extra skins (Ember Night, Retro Buddy, Pastel Cards, Terminal and the five gallery skins) were never accepted or rejected by che.
