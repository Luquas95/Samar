#!/usr/bin/env bash
# Sestaví podepsané APK Samaru pro aarch64 (Android 9+). Vyžaduje Rust s cílem aarch64-linux-android,
# Android NDK (r23+) a Android SDK (build-tools, platforms), viz CONTRIBUTING.md → „Android“
# a docs/adr/0041-android-sestaveni.md.
#
# Použití: packaging/android/build-apk.sh [--debuggable] [--key SOUBOR.jks]
#   Bez --key se podepíše ladicím klíčem ~/.android/debug.keystore (jen pro vlastní zařízení).
#   --debuggable  APK s android:debuggable (run-as, čtení vaultu v úložišti aplikace přes adb).
# Výstup: target/android/samar.apk
# Proměnné: ANDROID_HOME (výchozí ~/Android/Sdk), ANDROID_NDK_HOME (výchozí nejnovější $ANDROID_HOME/ndk/*),
#           KEY_ALIAS / KEY_PASS (pro --key).
set -euo pipefail
cd "$(dirname "$0")/../.."
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
export ANDROID_HOME="$SDK"
KEYSTORE="$HOME/.android/debug.keystore"; ALIAS="androiddebugkey"; PASS="android"
DEBUG_MODE=()
while [ $# -gt 0 ]; do
    case "$1" in
        --key) KEYSTORE="${2:?--key SOUBOR.jks}"; ALIAS="${KEY_ALIAS:?KEY_ALIAS}"; PASS="${KEY_PASS:?KEY_PASS}"; shift 2 ;;
        --debug-key) shift ;;
        --debuggable) DEBUG_MODE=(--debug-mode); shift ;;
        *) echo "build-apk.sh: neznámá volba $1" >&2; exit 2 ;;
    esac
done
BT="$(find "$SDK/build-tools" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -1)"
PLATFORM="$(find "$SDK/platforms" -mindepth 1 -maxdepth 1 -type d -name 'android-*' 2>/dev/null | sort -V | tail -1)/android.jar"
[ -n "$BT" ] && [ -f "$PLATFORM" ] || { echo "build-apk.sh: v $SDK chybí build-tools nebo platforms;android-*" >&2; exit 1; }
[ -f "$KEYSTORE" ] || { echo "build-apk.sh: chybí klíč $KEYSTORE (ladicí vytvoří Android Studio, nebo keytool, viz CONTRIBUTING.md)" >&2; exit 1; }
LLVM="$(packaging/android/android-cargo.sh --llvm)"

# Paměťově šetrné sestavení (LTO vypnuté).
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_DEBUG=false
packaging/android/android-cargo.sh build --release --lib -p samar-app

out=target/android; rm -rf "$out"; mkdir -p "$out/lib/lib/arm64-v8a"
cp target/aarch64-linux-android/release/libsamar_app.so "$out/lib/lib/arm64-v8a/"
"$LLVM/bin/llvm-strip" "$out/lib/lib/arm64-v8a/libsamar_app.so"

# Zdroje (téma s opt-outem edge-to-edge pro Android 15, values-v35) potřebují platformu API 35+.
"$BT/aapt2" compile --dir packaging/android/res -o "$out/res.zip"
"$BT/aapt2" link -o "$out/base.apk" -I "$PLATFORM" "${DEBUG_MODE[@]}" \
    --manifest packaging/android/AndroidManifest.xml "$out/res.zip"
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
