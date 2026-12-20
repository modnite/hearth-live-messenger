# Hearth Live Messenger

Messenger clients for a self-hosted Hearth server (for example https://call.cdsrv.com):
chats, groups, voice notes, stickers and GIFs, and fully native video calls. One design
across Windows, Linux and Android.

## Download

Windows and Linux builds are on the [Releases](https://github.com/modnite/hearth-live-messenger/releases) page.

- **Windows:** run `Hearth-Live-Messenger-Setup.exe`. It installs for your user only (no admin),
  and updates an earlier install in place. The installer is not signed yet, so Windows may warn
  about an unknown publisher: "More info", then "Run anyway". Uninstall from Apps in Settings.
- **Arch Linux:** `sudo pacman -U hearth-live-messenger-*.pkg.tar.zst`.
- **Other Linux (x64):** `chmod +x Hearth-Live-Messenger-x86_64.AppImage` and run it. It adds its
  own menu entry on first start.

Sign in with your Hearth server address.

## The clients

| Client | Where | Stack | Build |
|---|---|---|---|
| Windows and Linux | `desktop/` | Rust, Slint UI, LiveKit Rust SDK (native calls) | `cargo build --release` in `desktop/` (CI: `.github/workflows/desktop.yml`) |
| Android | `ember-android/` | Kotlin, Jetpack Compose | `./gradlew assembleDebug` in `ember-android/` |

The Rust desktop app is one codebase for Windows and Linux: `hearth-core` (server API,
session, stickers), `hearth-call` (calls) and `hearth-app` (the Slint UI in
`hearth-app/ui/`). Its colours come from the Android client
(`desktop/tools/gen_palette.py`), so the family looks the same everywhere.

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
