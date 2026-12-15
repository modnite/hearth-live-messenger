#!/bin/sh
# Builds the signed release APK into android/dist.
set -e
here=$(cd "$(dirname "$0")" && pwd)
sdk=${ANDROID_HOME:-$HOME/android-sdk}
pass=$(head -n1 "$here/signing/PASSWORD.txt")
mkdir -p "$here/dist"
dotnet publish "$here/HearthLiveMessenger.Android" -c Release \
  -p:AndroidSdkDirectory="$sdk" \
  -p:AndroidKeyStore=true \
  -p:AndroidSigningKeyStore="$here/signing/hearth-live-messenger.keystore" \
  -p:AndroidSigningKeyAlias=hlm \
  -p:AndroidSigningKeyPass="$pass" -p:AndroidSigningStorePass="$pass"
cp "$here/HearthLiveMessenger.Android/bin/Release/net8.0-android/publish/org.hearth.livemessenger-Signed.apk" \
   "$here/dist/HearthLiveMessenger-1.0.0.apk"
echo "$here/dist/HearthLiveMessenger-1.0.0.apk"
