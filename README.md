# Hearth Live Messenger

Chats, groups and video calls on Windows, Linux and Android, through a [Hearth server](https://github.com/modnite/hearth-server)
you or a friend runs.

<img src="site/assets/preview.webp" alt="The chat list and a chat on a computer, and the same chat on a phone">

<p>
<img src="site/shots/call.webp" alt="A video call with four people" width="56%">
<img src="site/shots/photo.webp" alt="Drawing on a photo before sending it" width="42%">
</p>
<p>
<img src="site/shots/phone-list.webp" alt="Chats on a phone" width="24%">
<img src="site/shots/phone-group.webp" alt="A group on a phone" width="24%">
<img src="site/shots/phone-stickers.webp" alt="Stickers on a phone" width="24%">
<img src="site/shots/phone-dark-violet.webp" alt="The dark theme with a violet accent" width="24%">
</p>

## Download

Everything is on the [Releases](https://github.com/modnite/hearth-live-messenger/releases) page. The computer apps are under
`desktop-v…` and the phone app is under `android-v…`.

- **Windows:** run `Hearth-Live-Messenger-Setup.exe`. It installs for your user only and updates an earlier install in place.
  The installer is not signed, so Windows may warn about an unknown publisher: "More info", then "Run anyway". The first
  install asks for permission to leave Hearth's folder out of Defender scans. Uninstall from Apps in Settings.
- **Arch Linux:** `sudo pacman -U hearth-live-messenger-*.pkg.tar.zst`.
- **Other Linux (x64):** `chmod +x Hearth-Live-Messenger-x86_64.AppImage` and run it. It adds its
  own menu entry on first start.
- **Android 8 or later:** open `Hearth-Live-Messenger-<version>.apk` on the phone.

Sign in with your Hearth server address.

## The clients

| Client | Where | Stack | Build |
|---|---|---|---|
| Windows and Linux | `desktop/` | Rust, Slint UI, LiveKit Rust SDK (native calls) | `cargo build --release` in `desktop/` |
| Android | `hearth-android/` | Kotlin, Jetpack Compose | `./gradlew assembleDebug` in `hearth-android/` |

The Rust desktop app is one codebase for Windows and Linux: `hearth-core` (server API, session, stickers),
`hearth-call` (calls), `hearth-app` (the app, with its Slint screens in `hearth-app/ui/`) and `media/` (video decoding, on
FFmpeg and dav1d). Its colours come from the Android client (`desktop/tools/gen_palette.py`), so the family looks the same
everywhere.

### Older clients

These are kept until the new ones fully replace them:

| Client | Where | Stack |
|---|---|---|
| Windows (WPF) | `src/`, `tests/`, `tools/` | .NET Framework 4.8 (see `windows-README.md`) |
| Linux (Avalonia) | `linux/` | .NET 8, shares `src/HearthLiveMessenger.Core` |
| Android (Avalonia) | `android/` | .NET 8 Android, shares Core and the Linux UI |

## Not in git

- Android signing keys. Copy them in from the project files before building a release;
  every update must be signed with the same key.
- Build outputs and any test-server data or passwords.

## The website

`site/` is the website, plain HTML and CSS. A push to `main` that changes it puts it online (`.github/workflows/site.yml`).
Its screenshots are drawn from the real apps with made-up people by `tools/site-shots/make.sh`.
