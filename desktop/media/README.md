# hearthmedia

The video library of the Hearth apps. It opens phone, camera and PC videos (MP4, MOV, MKV, WebM, AVI, WMV, FLV, MPEG, TS, OGV, 3GP; H.264, HEVC, VP8,
VP9, AV1, MPEG-4, ProRes and older ones, 10-bit and HDR included) and gives back pictures and sound.

- `hearthmedia.c`, `hearthmedia.h`: our own part. `android.c`: the same for Kotlin.
- `build.sh linux|windows|android` builds it. The results are kept in the repository, so an app build needs none of the tools:
  `prebuilt/windows/hearthmedia.dll` and `prebuilt/linux/libhearthmedia.so` go next to the desktop app,
  `hearth-android/app/src/main/jniLibs/arm64-v8a/libhearthmedia.so` into the Android app. After a change here, build all three.
- Tests: `HEARTH_VIDEOS=<folder of videos> cargo test -p hearth-app every_kind -- --nocapture`, and `SoftVideoTest` on Android.

It contains [FFmpeg](https://ffmpeg.org) 9.1, decoders only, under the LGPL 2.1 or later, and
[dav1d](https://code.videolan.org/videolan/dav1d) 1.5.5 under the BSD licence, both unmodified. `build.sh` names the exact
sources and settings, `hearthmedia-licenses.txt` has the licences and ships with the apps. It is a separate file on purpose: you can build your own and put it in its place.
