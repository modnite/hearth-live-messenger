# Hearth Live Messenger for Android

A native Android build of the client with the same look as the Windows and Linux
ones. Avalonia 11 on .NET 8, like the Linux client, and it shares that client's
code rather than copying it:

- `HearthLiveMessenger.Core` is the Windows Core, compiled through
  `linux/HearthLiveMessenger.Core.Linux`.
- The Linux window code (`MainWindow`, `ConversationWindow`, the dialogs, the
  contact list, emoticons, status menu) is compiled as-is. On Android the name
  `Window` in those files resolves to `Mobile/Window.cs`, which turns each window
  into a page of the phone's one screen (`Mobile/PhoneShell.cs`): Show pushes it,
  Close pops it, ShowDialog draws it as a sheet, Back closes the top one.
- Only the layouts differ: `Pages/*.axaml` are phone-sized versions with the same
  names, scaled so their design width fills the screen. The art is the Windows
  client's, unchanged.
- Phone-only setup lives in `Pages/*.Phone.cs` partial classes (`IPhonePage`).

Private, like the rest of the project. Not for redistribution.

## Install

Copy `HearthLiveMessenger-1.0.0.apk` to the phone and open it. Android asks once
to allow installs from your files app or browser. Android 8.0 or later.

The sign-in page signs in to `https://call.cdsrv.com`; **Change** under the sign-in
button points it at another Hearth server.

## What the phone adds

- **Staying signed in:** while signed in, a quiet "Signed in" notification keeps the
  connection open in the background (Options, "Stay signed in when I leave the app").
  No Google push service is involved. Back on the contact list leaves the app running.
- **Messages:** with the app open, the client's "says:" toast slides down from the
  top. In the background it is an Android notification; tapping either opens the chat.
- **Nudges** shake the conversation and buzz the phone.
- **Touch:** tap a contact to open the chat, long-press for its menu.
- **Calls** ring with a full-screen call notification (Answer/Decline on the lock
  screen). Sound and video run in Android's WebView on the same LiveKit call page
  the Windows client uses (`src/HearthLiveMessenger.App/Assets/call`). Calls start
  as voice; Video turns the camera on. Speaker switches between earpiece (or a
  headset) and the loudspeaker. A notification keeps the call alive with the
  screen off.

## Build

Needs the .NET 8 SDK with the Android workload (`dotnet workload install android`),
the Android SDK with platform 34, and a JDK 17 or later.

```
android/build-android.sh            # signed APK in android/dist
```

The APK is signed with `signing/hearth-live-messenger.keystore`. Keep that file:
Android only installs an update signed with the same key as the installed app.
Its passwords are in `signing/PASSWORD.txt`. Neither file is in git: copy the
`signing/` folder in from the project files (or che's PC) before building.

## Preview without a phone

`tools/PhonePreview` lays the same pages out at a phone's size (412 x 892) with
Avalonia's headless platform and saves screenshots, against any Hearth server:

```
dotnet run --project android/tools/PhonePreview -- http://localhost:8080 shots [direct-room-id] [group-room-id]
```

It signs in as the test accounts che, alice and bob (password `password123`).
