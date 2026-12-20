# Hearth Live Messenger

A Windows Live Messenger 2009 style client for a self-hosted Hearth server
(default https://call.cdsrv.com). **Private repository:** the original client is a
friend's work and is not published.

| Client | Where | Stack | Build |
|---|---|---|---|
| Windows | `src/`, `tests/`, `tools/` | WPF, .NET Framework 4.8 | `dotnet build HearthLiveMessenger.sln` (see `windows-README.md`) |
| Linux | `linux/` | Avalonia on .NET 8, shares Core | `linux/packaging/build-linux.sh` (AppImage, Arch package, tarball) |
| Android | `android/` | Avalonia on .NET 8 Android, shares Core + Linux UI | `android/build-android.sh` |
| Windows + Linux (Rust, current) | `desktop/` | Rust, Slint UI, LiveKit Rust SDK (native calls) | `cargo build --release` in `desktop/` (CI: `.github/workflows/desktop.yml`) |
| Android (Ember, current) | `ember-android/` | Kotlin, Jetpack Compose | `./gradlew assembleDebug` in `ember-android/` (history from modnite/ember-android, which still ships its releases) |

All three clients share `src/HearthLiveMessenger.Core` (protocol, session, transcript
store) and the skin art in `src/HearthLiveMessenger.App/Assets`.

- What changed in the Windows polish pass: `windows-WHATS-NEW.md`.
- Unit tests (72): `tools\test.ps1` on Windows, or `dotnet test linux/HearthLiveMessenger.Tests.Linux` anywhere.

## Not in git

- The Android signing key (`android/signing/hearth-live-messenger.keystore` and
  `PASSWORD.txt`). Copy the `signing/` folder in from the project files before
  building; every update must be signed with that same key.
- Build outputs (APK, AppImage, packages) and any test-server data or passwords.
