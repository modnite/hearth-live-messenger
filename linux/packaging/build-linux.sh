#!/bin/bash
# Builds the Linux client and packs it three ways into linux/dist:
#   - hearth-live-messenger-<ver>-linux-x64.tar.gz  (self-contained, run in place)
#   - Hearth_Live_Messenger-<ver>-x86_64.AppImage
#   - hearth-live-messenger-<ver>-1-x86_64.pkg.tar.zst (Arch, via makepkg)
# Needs the .NET 8 SDK. AppImage needs appimagetool (APPIMAGETOOL=path, or on PATH);
# the Arch package needs makepkg. Steps whose tool is missing are skipped.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
LINUX="$(dirname "$HERE")"
VER=1.1.0
NAME=hearth-live-messenger
DIST="$LINUX/dist"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$DIST"

echo "== publish"
dotnet publish "$LINUX/HearthLiveMessenger.Linux/HearthLiveMessenger.Linux.csproj" \
  -c Release -r linux-x64 --self-contained true -p:DebugType=none -o "$WORK/$NAME-$VER"
rm -f "$WORK/$NAME-$VER"/*.pdb
# Publish keeps the build umask; installed files must be readable by everyone.
find "$WORK/$NAME-$VER" -type d -exec chmod 755 {} +
find "$WORK/$NAME-$VER" -type f -exec chmod 644 {} +
chmod 755 "$WORK/$NAME-$VER/$NAME"

echo "== tarball"
tar -C "$WORK" -czf "$DIST/$NAME-$VER-linux-x64.tar.gz" "$NAME-$VER"

ICO="$LINUX/../src/HearthLiveMessenger.App/Assets/app.ico"
convert "${ICO}[0]" "$WORK/icon-16.png"
convert "${ICO}[1]" "$WORK/icon-32.png"
rsvg-convert -w 256 -h 256 "$HERE/$NAME.svg" -o "$WORK/icon-256.png"

TOOL="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
if [ -n "$TOOL" ]; then
  echo "== AppImage"
  APPDIR="$WORK/AppDir"
  mkdir -p "$APPDIR/usr/lib" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
  cp -a "$WORK/$NAME-$VER" "$APPDIR/usr/lib/$NAME"
  install -m755 "$HERE/AppRun" "$APPDIR/AppRun"
  cp "$HERE/$NAME.desktop" "$APPDIR/$NAME.desktop"
  cp "$HERE/$NAME.desktop" "$APPDIR/usr/share/applications/"
  cp "$WORK/icon-256.png" "$APPDIR/$NAME.png"
  cp "$WORK/icon-256.png" "$APPDIR/usr/share/icons/hicolor/256x256/apps/$NAME.png"
  ln -s "$NAME.png" "$APPDIR/.DirIcon"
  RUNTIME_ARG=()
  [ -n "${APPIMAGE_RUNTIME:-}" ] && RUNTIME_ARG=(--runtime-file "$APPIMAGE_RUNTIME")
  ARCH=x86_64 "$TOOL" --appimage-extract-and-run "${RUNTIME_ARG[@]}" -n "$APPDIR" \
    "$DIST/Hearth_Live_Messenger-$VER-x86_64.AppImage"
else
  echo "-- appimagetool not found, skipping AppImage"
fi

if command -v makepkg >/dev/null; then
  echo "== Arch package"
  PKG="$WORK/pkg"
  mkdir -p "$PKG"
  cp "$HERE/PKGBUILD" "$HERE/$NAME.desktop" "$HERE/$NAME.svg" "$HERE/$NAME.sh" \
     "$WORK/icon-16.png" "$WORK/icon-32.png" "$DIST/$NAME-$VER-linux-x64.tar.gz" "$PKG/"
  if [ "$(id -u)" = 0 ]; then
    # makepkg refuses to run as root; hand the folder to a throwaway user.
    id hlmbuild >/dev/null 2>&1 || useradd -r -M hlmbuild
    chmod 755 "$WORK"; chown -R hlmbuild "$PKG"
    (cd "$PKG" && runuser -u hlmbuild -- env PKGDEST="$PKG" PKGEXT=.pkg.tar.zst makepkg -f --nodeps ${MAKEPKG_FLAGS:-})
    cp "$PKG"/*.pkg.tar.* "$DIST/"
  else
    (cd "$PKG" && PKGDEST="$DIST" PKGEXT=.pkg.tar.zst makepkg -f --nodeps ${MAKEPKG_FLAGS:-})
  fi
  cp "$HERE/PKGBUILD" "$DIST/PKGBUILD"
else
  echo "-- makepkg not found, skipping Arch package"
fi

ls -lh "$DIST"
