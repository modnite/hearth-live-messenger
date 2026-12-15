# Hearth Live Messenger: handoff for Bryan

Hi Bryan. This is everything che and Claude did on the client family in December 2026, so you
can pick it up from here. The Windows and Linux clients are the finished part. Android runs but
still has the two bugs listed under [Known bugs](#known-bugs).

Everything lives in this private repo (`modnite/hearth-live-messenger`). All three clients
share one Core and one set of art, so a fix in `src/HearthLiveMessenger.Core` or in
`src/HearthLiveMessenger.App/Assets` reaches every client.

| Client | Folder | Stack | State |
|---|---|---|---|
| Windows | `src/`, `tests/`, `tools/` | WPF, .NET Framework 4.8 | Polished, in daily use |
| Linux | `linux/` | Avalonia 11 on .NET 8 | Done: AppImage + Arch package |
| Android | `android/` | Avalonia 11 on .NET 8 Android | Runs; UI breaks in places, camera bug in calls |
| Server | separate repo `modnite/hearth-server` | Node/TypeScript + LiveKit | Live at `https://call.cdsrv.com` |

Sign-in is by **Hearth username** (3 to 24 letters, numbers, `.`, `-`, `_`), never email.
The app is called **Hearth Live Messenger** everywhere. The look stays the pixel-faithful
Messenger 2009 (14.0) skin: refine it, don't redesign it.

---

## 1. Windows client

### What changed in this pass

The full list with reasons is in [`windows-WHATS-NEW.md`](windows-WHATS-NEW.md). The short version:

- **Sharp at 125%, 150% and up.** GDI+ text is rasterised at the real screen scale instead of
  being drawn at 100% and stretched; art is smoothed at in-between scales and stays
  pixel-exact at 100% and 200%. Per-monitor DPI on Windows 10/11 (`Rendering/DpiArt.cs`,
  `Rendering/GdiText.cs`, `app.manifest`).
- **Rebranded to Hearth.** Titles, tray, balloon and the toast (whose old title was baked into
  the image, now drawn live). Sign-in asks for a Hearth username.
- **Behaves like Messenger did.** Taskbar flashing for chats not in front
  (`Infrastructure/TaskbarFlash.cs`), Busy mutes sounds and toasts, automatic Away after
  5 minutes idle (`Infrastructure/IdleWatcher.cs`, switchable in Options), "(Appear offline)".
- **Finished the temporary bits.** Sign-in progress with Cancel, a soft error panel,
  contact-list footer with a connection dot, errors while signed in shown in the news bar.
- **Skinned dialogs.** Messenger-style buttons and check boxes everywhere, a skinned
  question box (`MessageDialog.cs`) replacing the stock one, and confirmations on Remove
  contact, Block and Leave group.
- **Calls rebuilt for reliability** (see [section 5](#5-calls-and-the-server)): new shared
  call page, async leave (the old one deadlocked WebView2), same device id on socket and token.

### Screenshots

| | |
|---|---|
| ![Sign-in](docs/screenshots/windows/00-signin.png) | ![Contact list](docs/screenshots/windows/01-contact-list.png) |
| ![Conversation](docs/screenshots/windows/04-conversation-direct.png) | ![Group](docs/screenshots/windows/08-conversation-group.png) |
| ![Status menu](docs/screenshots/windows/03-status-menu.png) | ![Emoticons](docs/screenshots/windows/06-emoticon-picker.png) |
| ![Delete confirm](docs/screenshots/windows/07-delete-confirm.png) | ![Toast](docs/screenshots/windows/09-toast.png) |
| ![Options](docs/screenshots/windows/10-options.png) | ![Call window](docs/screenshots/windows/11-call-window.png) |

### Build and run

Needs a .NET SDK (8 or 10 both work) on Windows. The net48 reference assemblies come from
NuGet, so no targeting pack is needed.

```powershell
dotnet build HearthLiveMessenger.sln -c Release --source https://api.nuget.org/v3/index.json
src\HearthLiveMessenger.App\bin\Release\net48\HearthLiveMessenger.exe
powershell -ExecutionPolicy Bypass -File tools\test.ps1     # 72 unit tests
```

Needs the WebView2 runtime for calls (built into Windows 10/11). Profile data (saved
sign-in, window placement, settings) is in `%LOCALAPPDATA%\HearthLiveMessenger`.

Older reference notes are in [`windows-README.md`](windows-README.md). The many `tools/*.ps1`
scripts are the pixel-matching tools used to rebuild the skin (measure, crop, compare against
real WLM captures); you only need them for art work. `tools/live-smoke` is a read-only test
against a live server; it reads `HEARTH_URL`, `HEARTH_USER`, `HEARTH_PASS` from the environment.

### Where things live

```
src/HearthLiveMessenger.Core/       HTTP + WebSocket client, DTOs, presence, transcript store (shared by all clients)
src/HearthLiveMessenger.App/        WPF app: MainWindow (contact list), ConversationWindow, CallWindow, Toast, Options
  ContactList/                      contact list presenter
  Rendering/                        GDI text, DPI-aware art, field overlays
  Infrastructure/                   tray, sounds, settings, idle watcher, taskbar flash, CallMediaView (WebView2)
  Assets/                           skin PNGs, sounds, the call page (Assets/call), and Assets/svg (vector redraws)
tests/HearthLiveMessenger.Tests/    unit tests
```

---

## 2. Linux client

A native build with the same look, not a port of the UI toolkit: Avalonia 11 on .NET 8. It
compiles the Windows Core sources unchanged (`linux/HearthLiveMessenger.Core.Linux`) and uses
the same art. Full notes: [`linux/README.md`](linux/README.md).

### Screenshots

| | |
|---|---|
| ![Sign-in](docs/screenshots/linux/signin.png) | ![Contact list at 150%](docs/screenshots/linux/list-150.png) |
| ![Chat at 150%](docs/screenshots/linux/chat-150.png) | ![Emoticons](docs/screenshots/linux/emo.png) |
| ![Status](docs/screenshots/linux/status.png) | ![Nudge](docs/screenshots/linux/nudge2.png) |

### Build and run

```bash
dotnet build linux/HearthLiveMessenger.Linux -c Release
dotnet run --project linux/HearthLiveMessenger.Linux -- --server https://call.cdsrv.com
dotnet test  linux/HearthLiveMessenger.Tests.Linux      # the same 72 Core tests, on .NET 8
linux/packaging/build-linux.sh                         # tarball, AppImage, Arch package into linux/dist
```

`build-linux.sh` uses `appimagetool` and `makepkg` and skips either if missing. Packaging is
**AppImage and Arch only, never snap or flatpak** (che's call).

### What differs from Windows

- `SavedSignIn.Linux.cs` replaces DPAPI with AES-256-GCM under a per-user key file.
- Fonts: Segoe UI if installed, else bundled Selawik (same metrics, OFL).
- Sounds: WMA converted to WAV, played through `pw-play`/`paplay`/`aplay`.
- Art: loads the SVG redraws first, PNG as fallback (`Rendering/AppImages.cs`).
  `HLM_RASTER_ART=1` forces the PNGs.
- Calls ring and hang up in the app, but audio/video open in the browser on the server's
  web call page (not the shared `call.js`).

---

## 3. The SVG art set

che asked for every skin asset to be redrawn as vector art so it stays sharp at any scale.

- Output: `src/HearthLiveMessenger.App/Assets/svg/<same name as the PNG>.svg`. Each SVG's
  viewBox is the PNG's 1x pixel size, so code that lays art out by pixel keeps working.
- Source: **don't hand-edit the SVGs.** They are generated by `tools/svgart/make.py` from
  `signin.py`, `avatar.py`, `plates.py`, `chat.py`, `emoticons.py` (shared helpers in
  `svglib.py`, font Liberation Serif Bold, OFL). Edit the Python and run
  `python3 tools/svgart/make.py [name ...]`.
- Used by: Linux and Android (via Avalonia.Svg.Skia 11.3.0, which needs
  `SkiaSharp.NativeAssets.<OS>` 3.116.1). Windows still uses the PNGs.
- Gotchas: Avalonia `ImageBrush` tiles can't take an SVG, so tiled backgrounds use gradient
  brushes. Status gems for menus are `gem-<status>.svg`. Several original emoticon PNGs were
  bad sprite crops (the rainbow cell has picker lines, `emo-40` "(cd)" is cut off); the SVGs
  draw the proper object.
- **Open item:** che felt some redraws are not faithful enough to the originals. Judge them
  against the real PNG build or a plain Lanczos zoom of the PNG, not an AI upscaler (that
  invents dark outlines and misled earlier work on the buddy and toolbar icons). Disabled
  toolbar buttons should be faded to about 50%.

Before/after (left PNG, right SVG):

![Contacts header](docs/screenshots/svg-art/ba-02-contacts.png)
![Chat](docs/screenshots/svg-art/ba-03-chat.png)

---

## 4. Android client

Avalonia on .NET 8 Android, sharing the Linux client's window code rather than copying it.
Full notes: [`android/README.md`](android/README.md).

- `Window` in the shared Linux code resolves to `Mobile/Window.cs`, which turns each window
  into a page of one phone screen (`Mobile/PhoneShell.cs`): Show pushes, Close pops,
  ShowDialog draws a sheet, Back closes the top page.
- Phone layouts are `Pages/*.axaml` with the same names as the desktop windows; phone-only
  setup is in `Pages/*.Phone.cs`.
- Text fields are real native Android `EditText`s laid over Avalonia
  (`Mobile/NativeTextBox.cs`, `Android/AndroidTextField.cs`), because Avalonia's own TextBox
  IME is broken with the Samsung keyboard.
- Calls run the same LiveKit call page in Android's WebView (`Android/WebViewCallSurface.cs`),
  with a full-screen ring notification and a foreground call service.

Build (needs .NET 8 + `dotnet workload install android`, Android SDK platform 34, JDK 17+, and
the signing folder from che, see [section 7](#7-secrets-and-access)):

```bash
android/build-android.sh        # signed APK in android/dist
```

`android/tools/PhonePreview` renders the phone pages headless against any Hearth server, for
screenshots without a phone.

**Avalonia-on-Android traps already found (each proven, don't re-learn them):**

- Nothing in `CustomizeAppBuilder` (or anything it calls) may touch `Dispatcher.UIThread`.
  Touching it that early makes it a `NullDispatcherImpl` forever: the first frame draws,
  then nothing updates, though taps still work. `MainActivity` logs `ui dispatcher: <impl>`
  under the `HLMDIAG` tag.
- A `Popup` with no logical parent opens at 0x0 (invisible but eats taps): give it a parent.
- `TopLevel.AutoSafeAreaPadding` must be off; `PhoneShell` applies its own insets.
- `MainActivity.OnBackPressed` must call base or Avalonia never sees Back.
- Native `EditText`s sit above Avalonia, so `NativeTextBox` hides itself under overlay popups.
- The Android theme must derive from `Theme.AppCompat` or Avalonia crashes at start.
- Diagnostic switches `--es hlm.bisect mini|noscale|nofont|...` and `BareActivity` are test
  scaffolding: remove before a release.

---

## 5. Calls and the server

Calls have three parts that can each fail: the **call page** (`src/HearthLiveMessenger.App/Assets/call/call.js`,
LiveKit in WebView2/WebView, host-agnostic, protocol documented in its header), the **host**
(Windows `CallWindow` + `Infrastructure/CallMediaView.cs`, the Android call service), and the
**server** (`realtime.ts`, `callHealth.ts` in hearth-server).

December fixes, in short: the mic is published first and never blocked by a camera failure;
a mic watchdog republishes a dead mic; stalled remote audio is resubscribed; the page rejoins
by itself after network or LiveKit outages; leaving is async (the old `Task.Wait()` deadlocked
WebView2); the preview's camera track is handed to the call instead of being reopened (phones
allow one camera user); and server 1.2.2 keeps a dropped socket's seat for 20 s and then for as
long as LiveKit holds the device ([hearth-server PR #1](https://github.com/modnite/hearth-server/pull/1)).
The full edge-case list with sources is `CALL-RELIABILITY.md` in the handoff zip.

Rules that matter:

- The media token's device must equal the WebSocket's `?device=` (`Session.DeviceId`), or the
  server treats the caller as a ghost.
- Never stop and reopen the camera between preview and call; hand the same track over.

### The live server (cdsrv)

- `call.cdsrv.com` runs on che's home server "cdsrv" (OpenMediaVault, Docker Compose project
  `hearth`, container `hearth-app`, image built from `/opt/hearth-src`, same code line as
  `modnite/hearth-server`). LiveKit runs as a separate container, so restarting hearth only
  blips chat sockets.
- Deploy with `deploy-hearth.sh` (in the zip's `tools/cdsrv/`): it backs up, rebuilds,
  recreates only the hearth container, health-checks and rolls back by itself.
  `--dry-run`, `--patch FILE`, `--rollback`. Run it as
  `ssh cdsrv 'bash -s' -- --dry-run < deploy-hearth.sh`.
- che's standing rule: server fixes go live on cdsrv, even during active calls.
- You need SSH access to cdsrv from che (see section 7).

---

## 6. Known bugs and open work

### Known bugs

1. **Android: camera won't turn on in a call.** che's call with you on Dec 15: his camera
   didn't come on and couldn't be turned on. Being reproduced and fixed now in a separate
   session; the fix will land as its own PR. The tree already has call diagnostics: the call
   page's console goes to logcat under the tag `HLMCALL` (`adb logcat -s HLMCALL`), and camera
   errors are shown on screen. Start points if it is still open: `Android/WebViewCallSurface.cs`
   (WebView camera permission grant and `onPermissionRequest`), the runtime CAMERA permission
   in `MainActivity`/`AndroidManifest.xml`, and the camera hand-over in `call.js`.
   `camera-test.mjs` in the zip tests the page side against a real LiveKit.
2. **Android: UI breaks in places.** Layouts break on some pages on che's Galaxy S23. Also
   being fixed in that separate session.

### Fixed since the handoff zip was made

The zip on che's desktop was built before these landed; pull `main` for them.

- **Android round 16 to 18** ([PR #2](https://github.com/modnite/hearth-live-messenger/pull/2)):
  redrawn avatar frames and figure, landscape fixes, file attach on Android, diagnostics for
  the reconnect bar and calls, and shared `call.js` changes. The PR lists toolbar buttons that
  are dead in the original Windows client too: they are unimplemented, not broken.
- **"Reconnecting to the server..." every 75 s when idle** (all clients): `HearthRealtime` in
  Core now sends an app-level ping. The server half is hearth-server 1.2.4
  ([hearth-server PR #3](https://github.com/modnite/hearth-server/pull/3)), which has to be live
  on cdsrv for the fix to work.
- The Android camera failure is still open (see above).

### Open work and limits

- SVG redraws need a fidelity pass (section 3).
- Linux opens calls in the browser instead of the shared call page.
- Networks that block UDP and everything but 443 can't do calls; LiveKit TURN-over-TLS on 443
  would fix it but needs a certificate and a port change on cdsrv.
- Android in the background on power-saving phones may cut WebView audio; the foreground call
  service is meant to stop that and needs checking on a real phone.
- Remove Android diagnostic switches and `BareActivity` before a release.

---

## 7. Secrets and access

Nothing secret is in git (`.gitignore` blocks `android/signing/`, `*.keystore`,
`PASSWORD.txt`, `secrets.json`, build outputs).

| What | Where it is | How to get it |
|---|---|---|
| Android signing key + passwords | `secrets/android-signing/` in che's handoff zip | Every Android update **must** be signed with this same key, or phones refuse the update. Copy it to `android/signing/` before building. Never commit it. |
| Test accounts on call.cdsrv.com | `secrets/` in the zip | For testing calls without using real accounts |
| SSH to cdsrv, server env (registration key, LiveKit keys) | che | Ask che; not in the zip |

---

## 8. Getting started checklist

1. Clone this repo; build Windows (`dotnet build HearthLiveMessenger.sln`) and run the tests.
2. Build Linux (`dotnet build linux/HearthLiveMessenger.Linux`) and run it against call.cdsrv.com.
3. Copy the signing folder from the zip to `android/signing/`, install the Android workload,
   run `android/build-android.sh`.
4. Work on branches and open PRs against `main`.
