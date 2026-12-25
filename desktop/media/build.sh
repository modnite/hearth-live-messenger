#!/usr/bin/env bash
# Builds hearthmedia, the small video library the clients play and thumbnail videos with: hearthmedia.c on top of FFmpeg (LGPL 2.1 or
# later) and dav1d (AV1, BSD). For the desktop also shrink.c, which makes videos smaller before they are sent, with OpenH264 (BSD).
# Android shrinks videos with the phone's own encoder and gets decoders only. One file per system, nothing else to install.
# Usage: build.sh linux|windows|android [work dir]     Result: prebuilt/<target>/, for android hearth-android's jniLibs
# (ABI=x86_64 builds android for an emulator; that one is not shipped).
# Needs: gcc, g++, nasm, meson, ninja, curl; for windows also gcc- and g++-mingw-w64-x86-64; for android ANDROID_NDK pointing at an NDK.
set -euo pipefail
T=${1:?linux, windows or android}
HERE=$(cd "$(dirname "$0")" && pwd)
W=$(realpath -m "${2:-$HOME/hearth-media-build}")
FF=9.1 FF_SHA=1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433
OH=2.7.0 OH_SHA=5178775c8b440073e70920e97d195efff721c0e56d0a78cc82c919e95d54924d
DV=1.5.5 DV_SHA=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e
mkdir -p "$W/$T"
cd "$W"
get() { [ -f "$2" ] || curl -fsSL -o "$2" "$1"; echo "$3  $2" | sha256sum -c --quiet; [ -d "${2%.tar.?z}" ] || tar xf "$2"; }
get https://ffmpeg.org/releases/ffmpeg-$FF.tar.xz ffmpeg-$FF.tar.xz $FF_SHA
get https://downloads.videolan.org/pub/videolan/dav1d/$DV/dav1d-$DV.tar.xz dav1d-$DV.tar.xz $DV_SHA
if [ "$T" != android ]; then
  get https://codeload.github.com/cisco/openh264/tar.gz/refs/tags/v$OH openh264-$OH.tar.gz $OH_SHA
fi

P="$W/$T/prefix"
CC=gcc AR=ar STRIP=strip CROSS=() MESON=() EXTRA_LD= LIBS="-lm -lpthread" OUT=libhearthmedia.so CFL="-O2 -fPIC"
case $T in
linux) ;;
windows)
  X=x86_64-w64-mingw32-
  CC=${X}gcc AR=${X}ar STRIP=${X}strip OUT=hearthmedia.dll CFL="-O2" LIBS="-lm -lbcrypt" EXTRA_LD="-static -static-libgcc"
  CROSS=(--enable-cross-compile --cross-prefix=$X --arch=x86_64 --target-os=mingw32 --disable-pthreads --enable-w32threads)
  printf '%s\n' '[binaries]' "c='$CC'" "ar='$AR'" "strip='$STRIP'" "windres='${X}windres'" "nasm='nasm'" '[host_machine]' "system='windows'" "cpu_family='x86_64'" "cpu='x86_64'" "endian='little'" > "$W/$T/cross.ini"
  MESON=(--cross-file "$W/$T/cross.ini") ;;
android)
  B="${ANDROID_NDK:?}/toolchains/llvm/prebuilt/linux-x86_64/bin"
  ABI=${ABI:-arm64-v8a} CPU=aarch64
  [ "$ABI" = x86_64 ] && CPU=x86_64 && T=android-x86_64 && P="$W/$T/prefix" && mkdir -p "$W/$T"
  CC=$B/$CPU-linux-android26-clang AR=$B/llvm-ar STRIP=$B/llvm-strip LIBS="-lm"
  EXTRA_LD="-Wl,-z,max-page-size=16384"
  CROSS=(--enable-cross-compile --arch=$CPU --target-os=android --cc="$CC" --ar="$AR" --strip="$STRIP" --nm="$B/llvm-nm" --ranlib="$B/llvm-ranlib")
  printf '%s\n' '[binaries]' "c='$CC'" "ar='$AR'" "strip='$STRIP'" "nasm='nasm'" '[host_machine]' "system='android'" "cpu_family='$CPU'" "cpu='$CPU'" "endian='little'" > "$W/$T/cross.ini"
  MESON=(--cross-file "$W/$T/cross.ini") ;;
esac

if [ ! -f "$P/lib/libdav1d.a" ]; then
  rm -rf "$W/$T/dav1d"
  meson setup "$W/$T/dav1d" dav1d-$DV "${MESON[@]}" --prefix="$P" --libdir=lib --buildtype=release --default-library=static \
    -Denable_tools=false -Denable_tests=false -Db_lto=false >/dev/null
  ninja -C "$W/$T/dav1d" install >/dev/null
fi

MAKE=()
if [ "$T" = linux ] || [ "$T" = windows ]; then
  if [ ! -f "$P/lib/libopenh264.a" ]; then
    # its own Makefile: the meson one leaves the x86 assembly unused, which makes it about half as fast
    rm -rf "$W/$T/openh264" && cp -r openh264-$OH "$W/$T/openh264"
    OS=linux; [ "$T" = windows ] && OS=mingw_nt
    make -C "$W/$T/openh264" -j"$(nproc)" OS=$OS ARCH=x86_64 CC="$CC" CXX="${X:-}g++" AR="$AR" PREFIX="$P" LIBDIR_NAME=lib install-static \
      >"$W/$T/openh264.log" 2>&1 || { grep -m5 -i error "$W/$T/openh264.log"; exit 1; }
  fi
  MAKE=(--extra-libs=-lstdc++ --enable-libopenh264 --enable-encoder=libopenh264,aac --enable-muxer=mp4)
fi

# What phones, cameras, browsers and older PCs make. Game and streaming oddities are left out on purpose: these files come from other
# people, and every decoder is code they can reach.
DEMUX=mov,matroska,avi,flv,mpegts,mpegps,mpegvideo,asf,ogg,h264,hevc,av1,ivf,obu,dv,flac,wav,w64,mp3,aac,ac3,eac3,dts,truehd,aiff,caf,au,amr,ape,wv,tta
VIDEO=h264,hevc,vvc,vp6,vp6f,vp8,vp9,libdav1d,mpeg1video,mpeg2video,mpeg4,msmpeg4v1,msmpeg4v2,msmpeg4v3,h263,h263i,h263p,flv,wmv1,wmv2,wmv3,vc1,mjpeg,mjpegb,theora,prores,prores_raw,dnxhd,dvvideo,rawvideo,v210,ffv1
AUDIO=aac,aac_latm,mp1float,mp2float,mp3float,ape,wavpack,tta,ac3,eac3,dca,truehd,opus,vorbis,flac,alac,wmav1,wmav2,wmapro,amrnb,amrwb,nellymoser,speex,pcm_s8,pcm_u8,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_f32be,pcm_f64le,pcm_alaw,pcm_mulaw,adpcm_ms,adpcm_ima_wav,adpcm_ima_qt,adpcm_swf
PARSE=h264,hevc,vvc,vp8,vp9,av1,mpeg4video,mpegvideo,h263,vc1,mjpeg,aac,aac_latm,mpegaudio,ac3,dca,mlp,opus,vorbis,flac,dnxhd
if [ ! -f "$P/lib/libavcodec.a" ]; then
  mkdir -p "$W/$T/ffmpeg" && cd "$W/$T/ffmpeg"
  PKG_CONFIG_LIBDIR="$P/lib/pkgconfig" "$W/ffmpeg-$FF/configure" --prefix="$P" "${CROSS[@]}" --pkg-config=pkg-config --pkg-config-flags=--static \
    --disable-everything --disable-autodetect --disable-programs --disable-doc --disable-network --disable-avdevice --disable-avfilter \
    --disable-debug --optflags=-O2 --disable-swscale-alpha --disable-iamf --enable-static --disable-shared --enable-pic --enable-libdav1d --extra-cflags="$CFL -I$P/include" --extra-ldflags="-L$P/lib" \
    --enable-demuxer=$DEMUX --enable-decoder=$VIDEO,$AUDIO --enable-parser=$PARSE "${MAKE[@]}" >"$W/$T/configure.log" || { tail -20 "$W/$T/configure.log"; exit 1; }
  make -j"$(nproc)" install >"$W/$T/make.log" 2>&1 || { grep -m5 -i error "$W/$T/make.log"; exit 1; }
fi
D="$HERE/prebuilt/$T"
[[ $T = android* ]] && D="$HERE/../../hearth-android/app/src/main/jniLibs/$ABI"
mkdir -p "$D"
SRC=("$HERE/hearthmedia.c")
if [[ $T = android* ]]; then
  SRC+=("$HERE/android.c")
else
  SRC+=("$HERE/shrink.c") EXTRA_LIBS="-lopenh264 -l:libstdc++.a"
fi
$CC $CFL -fno-math-errno -fno-trapping-math -Wall -shared -fvisibility=hidden -I"$P/include" -o "$D/$OUT" "${SRC[@]}" -L"$P/lib" -Wl,--gc-sections -Wl,-Bsymbolic $EXTRA_LD \
  -Wl,--start-group -lavformat -lavcodec -lswscale -lswresample -lavutil -ldav1d ${EXTRA_LIBS:-} -Wl,--end-group $LIBS
$STRIP --strip-unneeded "$D/$OUT"
ls -la "$D/$OUT"
