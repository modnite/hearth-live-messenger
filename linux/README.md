# Hearth Live Messenger for Linux

A native Linux build of the client with the same look as the Windows one. It is
Avalonia 11 on .NET 8. It compiles the Windows client's `HearthLiveMessenger.Core`
sources as they are and uses the same art from `src/HearthLiveMessenger.App/Assets`,
so a fix in Core or a change to the art reaches both clients.

Private, like the rest of the project. Not for redistribution.

## Install

- **Arch:** `sudo pacman -U hearth-live-messenger-1.0.0-1-x86_64.pkg.tar.zst`
- **Any distro:** `chmod +x Hearth_Live_Messenger-1.0.0-x86_64.AppImage` and run it.
  Without FUSE 2, add `--appimage-extract-and-run`.
- **No install:** unpack `hearth-live-messenger-1.0.0-linux-x64.tar.gz` and run
  `hearth-live-messenger` inside it.

No snap or flatpak, on purpose.

## Run

`hearth-live-messenger [--server https://call.cdsrv.com] [--no-tray]`

The server can also come from `HEARTH_URL`, or from the last saved sign-in.
Settings and the saved sign-in live in `~/.local/share/HearthLiveMessenger`
(`HLM_DATA_DIR` overrides). The saved password is encrypted with AES-256-GCM
under a key file only you can read, in place of Windows DPAPI.

Sounds play through `pw-play`, `paplay` or `aplay`, whichever is installed.
Calls ring, answer and hang up in the app; the audio and video open in your
browser on the server's call page.

## Build

Needs the .NET 8 SDK.

```
dotnet build linux/HearthLiveMessenger.Linux -c Release
dotnet test  linux/HearthLiveMessenger.Tests.Linux        # the Windows Core tests, on .NET 8
linux/packaging/build-linux.sh                          # tarball, AppImage and Arch package in linux/dist
```

`build-linux.sh` uses `appimagetool` (set `APPIMAGETOOL` to its path) and
`makepkg`, and skips either one if it is missing. On Arch you can also put the
tarball next to `packaging/PKGBUILD` and run `makepkg -si`.

## What differs from Windows

- `SavedSignIn.Linux.cs` replaces `SavedSignIn.cs` (DPAPI is Windows only). Same class and format of the file, other encryption.
- Fonts: Segoe UI if installed, else the bundled Selawik, which has Segoe UI's metrics (OFL, `Assets/fonts/OFL.txt`).
- Sounds: the WMA files converted to WAV.
- One copy per user through a socket in `$XDG_RUNTIME_DIR`, like the Windows single-instance check.
