#!/usr/bin/env bash
# Builds the Linux release (AppImage + Arch package) inside Docker, so the build host (cdsrv) needs nothing but
# docker and git. Usage: build-linux.sh <git ref> [out dir]
#   Caches (cargo registry, source, target dir, rustup) live in docker volumes hearth-desktop-*, so later builds are quick.
#   Output: <out>/Hearth-Live-Messenger-x86_64.AppImage and <out>/hearth-live-messenger-<ver>-1-x86_64.pkg.tar.zst
set -euo pipefail
REF=${1:?git ref (branch, tag or commit)}
OUT=$(realpath -m "${2:-$HOME/hearth-desktop-out}")
REPO=https://github.com/modnite/hearth-live-messenger.git
mkdir -p "$OUT"
rm -f "$OUT"/*.AppImage "$OUT"/*.pkg.tar.zst

# The system packages go into an image of their own, rebuilt only when this list changes (or remove the image by hand).
docker build -q -t hearth-desktop-build - >/dev/null <<'IMG'
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq git curl wget ca-certificates gnupg lsb-release software-properties-common \
  file pkg-config build-essential libpulse-dev libasound2-dev libx11-dev libxext-dev libxfixes-dev libxrandr-dev \
  libxdamage-dev libxcomposite-dev libxtst-dev libxcursor-dev libxi-dev libgbm-dev libdrm-dev libva-dev libglib2.0-dev \
  libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libv4l-dev libudev-dev libdbus-1-dev \
  && wget -q https://apt.llvm.org/llvm.sh && bash llvm.sh 21 && apt-get install -y -qq libc++-21-dev libc++abi-21-dev lld-21
IMG

docker run --rm -i \
  -v hearth-desktop-cargo:/root/.cargo -v hearth-desktop-rustup:/root/.rustup -v hearth-desktop-target:/target \
  -v hearth-desktop-src:/src -v "$OUT":/out -e REF="$REF" -e REPO="$REPO" hearth-desktop-build bash -s <<'IN'
set -euo pipefail
export CARGO_TARGET_DIR=/target CC=clang-21 CXX=clang++-21 PATH=/root/.cargo/bin:$PATH
command -v cargo >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
rustup update stable >/dev/null 2>&1 || true
# the checkout is kept between builds: a fresh one gives every file a new date, and cargo then rebuilds all of ours
[ -d /src/.git ] || git clone -q "$REPO" /src
cd /src && git fetch -q origin "$REF" && git checkout -q --force FETCH_HEAD && git clean -fdxq
cd desktop && cargo build --release -p hearth-app
cd /src
V=$(grep -m1 '^version' desktop/Cargo.toml | cut -d'"' -f2)
rm -rf pkg AppDir && mkdir -p pkg AppDir/usr/bin AppDir/usr/lib/hearth-live-messenger
cp /target/release/hearth-app pkg/hearth-live-messenger
python3 desktop/tools/build/older_glibc.py pkg/hearth-live-messenger 2.35 || echo "WARNING: this build will not start on distributions older than Ubuntu 24.04"
cp desktop/media/prebuilt/linux/libhearthmedia.so desktop/media/hearthmedia-licenses.txt pkg/
cp desktop/hearth-app/ui/icons/hearth-256.png pkg/hearth-live-messenger.png
cp desktop/packaging/linux/hearth-live-messenger.desktop desktop/packaging/linux/PKGBUILD pkg/
sed -i "s/^pkgver=.*/pkgver=$V/" pkg/PKGBUILD
cp pkg/hearth-live-messenger AppDir/usr/bin/
cp pkg/libhearthmedia.so pkg/hearthmedia-licenses.txt AppDir/usr/lib/hearth-live-messenger/
cp pkg/hearth-live-messenger.desktop pkg/hearth-live-messenger.png AppDir/
cp desktop/packaging/linux/AppRun AppDir/
ln -s hearth-live-messenger.png AppDir/.DirIcon
test -s AppDir/hearth-live-messenger.png && grep -qx "Icon=hearth-live-messenger" AppDir/hearth-live-messenger.desktop
wget -q https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x appimagetool-x86_64.AppImage
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 VERSION=$V ./appimagetool-x86_64.AppImage AppDir /out/Hearth-Live-Messenger-x86_64.AppImage
rm -rf /out/pkg && cp -r pkg /out/pkg
IN

docker run --rm -i -v "$OUT":/out archlinux:latest bash -s <<'IN'
set -euo pipefail
pacman -Syu --noconfirm --needed base-devel >/dev/null
useradd -m builder
cp -r /out/pkg /home/builder/pkg && chown -R builder /home/builder/pkg
cd /home/builder/pkg && su builder -c "PKGDEST=/home/builder/pkg/out makepkg --nodeps --noconfirm" >/dev/null
bsdtar -tf out/*.pkg.tar.zst | grep -qx "usr/share/icons/hicolor/256x256/apps/hearth-live-messenger.png"
cp out/*.pkg.tar.zst /out/
rm -rf /out/pkg
IN
ls -la "$OUT"
