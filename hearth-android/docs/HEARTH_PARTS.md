# Hearth parts: the one component set for every Hearth client

Android (this repo) is the reference. Windows and Linux build the same parts with the same names, sizes and colours, so nothing in any client looks like it came from another app. Source of truth for each part: `app/src/main/java/org/hearth/messenger/ui/hearth/HearthKit.kt`, `Dialogs.kt`, `HearthTokens.kt`, `HearthPalette.kt`, `HearthPress.kt`.

Rules: no stock toolkit widgets on screen (no Material/Fluent/GTK buttons, text fields, chips, tabs, dialogs, progress bars, ripples). No hint or explainer text bands. Every popup closes on outside tap / Escape unless closing would lose data for good.

## Colour and type
- Palettes: Light, Dark (navy night sky), Black (true black). Every colour is a token (`H.Surface`, `H.Text`, `H.Accent`, `H.Sky3`, `H.Scrim`...), never a literal. The accent/phone colour re-tints the blues by hue; presence, danger and call colours never tint.
- Font: Selawik. Styles: body 14/19, bold = body SemiBold, small 12.5/17 soft, tiny 11.5/15, section 16/21, title (on the sky band).
- Density: Comfortable and Compact (smaller rows, tiles, header) from one `compact` flag.

## Surfaces
| Part | What it is |
|---|---|
| `TitleBar(title, onBack, actions)` | Blue glossy page header with ‹ back. Every full page. |
| `Modifier.sky()` | "Sky band, clean edge": Sky2→Sky3 gradient ending in a 1px Line. Headers, strips (backup strip). |
| `drawerSheet()` / `drawerBed()` | The one drawer kind: docked under the message box, composer gradient, rounded top, grabber; message box follows a drag; everything above dims (`H.Scrim`), tap there closes. |
| `HearthDialog` / `HearthMenu` | The one popup: white rounded card, section-style title, body, pill buttons right-aligned (Cancel plain, confirm primary or danger). `confirm = null` for choice dialogs. `busy` locks it during work. |
| `HearthCard`, `NoticeStrip` | Grouped content; one-line notice with optional action. |

## Controls
| Part | What it is |
|---|---|
| `PillButton(text, Primary/Plain/Danger)` | The only button. Glossy pill. |
| `HearthIconButton` | Icon-only button, 40dp, rounded 12. |
| `ViewerButton` | Round dark-glass button over photos/video (close, play/pause). |
| `SearchPill` | The only search field: rounded pill, same in drawers, lists, share, sticker store. |
| `HearthField` | Form text field (5dp corners, 1px field line). Hint is the label. |
| `HearthSwitch`, `HearthCheck` | Toggles. |
| `PillTabs` | Text pill tabs (home nav, shared media). |
| `HearthChip` | Filter/source chip (GIF sources). |
| `SettingRow`, `BuddyRow`, `SectionTitle`, `CapsTitle` | List rows and headings. No icon chips on settings rows. |
| `FramedTile` + `PresenceSquare` | Framed picture tile with presence square (or plain rounded picture when tiles are off). |
| Press feedback (`HearthPress`) | Soft accent glow (alpha 0.14, 10dp corners), never a ripple. `hearthClick` applies it. |

## States
| Part | What it is |
|---|---|
| `HearthSpinner` | Thin accent ring (colour overridable for dark media). |
| `HearthProgress(progress or null)` | The only progress bar: 6dp, Sky3 track, accent fill; null slides. Downloads, backups, restores. |
| `HearthLoading`, `HearthError(msg, retry)`, `HearthEmpty(text)` | Loading place, error in Danger with Try again pill, soft empty words. |

## Media
- Picture viewer: black, pinch-zoom, `ViewerButton` close top-left.
- Video viewer: own controls (centre play/pause ViewerButton 64dp, bottom gradient with times and a thin seek bar: white 30% track, accent fill, white knob); tap toggles, auto-hide while playing.
- Voice message: round play button (accent on incoming, bubble-text colour on your own sky bubble), thin seek bar, time, × speed chip.

## Still to move on Android
Call strip and floating call picture (CallReturnBar, CallMini), and the leftover Android toasts.
