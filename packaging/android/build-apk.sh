#!/usr/bin/env bash
# Sestaví podepsané APK Samaru pro aarch64 (Android 9+). Vyžaduje NDK r27c a Android SDK
# (build-tools, platforms;android-36), viz docs/adr/0041-android-sestaveni.md.
#
# Použití: packaging/android/build-apk.sh [--debug-key | --key SOUBOR.jks]
#   Bez volby se podepíše ladicím klíčem ~/.android/debug.keystore (jen pro vlastní zařízení).
# Výstup: target/android/samar.apk
# Proměnné: ANDROID_HOME (výchozí ~/Android/Sdk), ANDROID_NDK_HOME (výchozí ~/Android/android-ndk-r27c),
#           KEY_ALIAS / KEY_PASS (pro --key).
set -euo pipefail
cd "$(dirname "$0")/../.."
SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
BT="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
PLATFORM="$(ls -d "$SDK"/platforms/android-* | sort -V | tail -1)/android.jar"
NDK="${ANDROID_NDK_HOME:-$HOME/Android/android-ndk-r27c}"
KEYSTORE="$HOME/.android/debug.keystore"; ALIAS="androiddebugkey"; PASS="android"
if [ "${1:-}" = "--key" ]; then KEYSTORE="$2"; ALIAS="${KEY_ALIAS:?KEY_ALIAS}"; PASS="${KEY_PASS:?KEY_PASS}"; fi

# Paměťově šetrné sestavení (LTO vypnuté); wrapper hlídá paměť a nikdy nespouští dva buildy.
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_DEBUG=false
# Android build přes --config patch (rquickjs-sys) přepíše Cargo.lock; po sestavení se vrátí.
cp Cargo.lock target/Cargo.lock.keep
"$HOME/Documents/CC/bin/android-cargo.sh" build --release --lib -p samar-app || { cp target/Cargo.lock.keep Cargo.lock; exit 1; }
cp target/Cargo.lock.keep Cargo.lock

out=target/android; rm -rf "$out"; mkdir -p "$out/lib/lib/arm64-v8a"
cp target/aarch64-linux-android/release/libsamar_app.so "$out/lib/lib/arm64-v8a/"
"$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip" "$out/lib/lib/arm64-v8a/libsamar_app.so"

"$BT/aapt2" link -o "$out/base.apk" -I "$PLATFORM" --manifest packaging/android/AndroidManifest.xml
# Nativní knihovna musí být v APK nekomprimovaná (zipalign ji pak zarovná na stránku).
python3 - "$out/base.apk" "$out/lib/lib/arm64-v8a/libsamar_app.so" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], "a") as apk:
    apk.write(sys.argv[2], "lib/arm64-v8a/libsamar_app.so", compress_type=zipfile.ZIP_STORED)
PY
"$BT/zipalign" -f -p 4 "$out/base.apk" "$out/aligned.apk"
"$BT/apksigner" sign --ks "$KEYSTORE" --ks-key-alias "$ALIAS" --ks-pass "pass:$PASS" \
    --out "$out/samar.apk" "$out/aligned.apk"
"$BT/apksigner" verify "$out/samar.apk" && ls -la "$out/samar.apk"
