#!/usr/bin/env bash
# Sestaví podepsané APK Samaru pro aarch64 (Android 9+). Vyžaduje Rust s cílem aarch64-linux-android,
# Android NDK (r23+), Android SDK (build-tools, platforms) a JDK (javac), viz CONTRIBUTING.md → „Android“,
# ADR 0041 a 0042 v interní dokumentaci (GameActivity a její Java knihovny
# z maven.lock, stažené jednou do $CARGO_TARGET_DIR/android-maven).
#
# Použití: packaging/android/build-apk.sh [--debuggable] [--key SOUBOR.jks]
#   Bez --key se podepíše ladicím klíčem ~/.android/debug.keystore (jen pro vlastní zařízení).
#   --debuggable  APK s android:debuggable (run-as, čtení vaultu v úložišti aplikace přes adb).
# Výstup: target/android/samar.apk (s CARGO_TARGET_DIR v $CARGO_TARGET_DIR/android/samar.apk)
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
for tool in javac jar curl unzip; do
    command -v "$tool" >/dev/null || { echo "build-apk.sh: chybí $tool (JDK, curl, unzip)" >&2; exit 1; }
done
LLVM="$(packaging/android/android-cargo.sh --llvm)"

# Paměťově šetrné sestavení (LTO vypnuté).
export CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_DEBUG=false
packaging/android/android-cargo.sh build --release --lib -p samar-app

target="${CARGO_TARGET_DIR:-target}"
out="$target/android"; rm -rf "$out"; mkdir -p "$out/lib/lib/arm64-v8a"
cp "$target/aarch64-linux-android/release/libsamar_app.so" "$out/lib/lib/arm64-v8a/"
"$LLVM/bin/llvm-strip" "$out/lib/lib/arm64-v8a/libsamar_app.so"

# Java knihovny GameActivity (ADR 0042): stažení podle maven.lock s kontrolou SHA-256.
cache="$target/android-maven"; mkdir -p "$cache" "$out/deps" "$out/flat"
lib_res=(); lib_packages=(); jars=()
while read -r sha url; do
    case "$sha" in ''|'#'*) continue ;; esac
    file="$cache/${url##*/}"
    if ! echo "$sha  $file" | sha256sum -c --status 2>/dev/null; then
        curl -fsSL -o "$file.part" "$url"
        echo "$sha  $file.part" | sha256sum -c --status || { echo "build-apk.sh: nesouhlasí SHA-256 u $url" >&2; exit 1; }
        mv "$file.part" "$file"
    fi
    case "$file" in
        *.jar) jars+=("$file") ;;
        *.aar)
            name="$(basename "$file" .aar)"; dir="$out/deps/$name"
            mkdir -p "$dir"; unzip -q -o "$file" -d "$dir"
            [ -f "$dir/classes.jar" ] && jars+=("$dir/classes.jar")
            for extra in "$dir"/libs/*.jar; do [ -f "$extra" ] && jars+=("$extra"); done
            lib_packages+=("$(sed -n 's/.*package="\([^"]*\)".*/\1/p' "$dir/AndroidManifest.xml" | head -1)")
            if [ -d "$dir/res" ] && [ -n "$(ls -A "$dir/res")" ]; then
                "$BT/aapt2" compile --dir "$dir/res" -o "$out/flat/$name.zip"
                lib_res+=(-R "$out/flat/$name.zip")
            fi ;;
    esac
done < packaging/android/maven.lock

# Zdroje (téma z AppCompatu, opt-out edge-to-edge pro Android 15 ve values-v35) potřebují platformu
# API 35+. Zdroje knihoven se přidají jako překryvy a aapt2 vygeneruje i jejich třídy R.
"$BT/aapt2" compile --dir packaging/android/res -o "$out/res.zip"
# Slovníky kontroly pravopisu s licencemi jako assets; SamarActivity je rozbalí do úložiště aplikace.
mkdir -p "$out/assets/dictionaries"
cp assets/dictionaries/* "$out/assets/dictionaries/"
"$BT/aapt2" link -o "$out/base.apk" -I "$PLATFORM" "${DEBUG_MODE[@]}" -A "$out/assets" \
    --manifest packaging/android/AndroidManifest.xml --auto-add-overlay "${lib_res[@]}" "$out/res.zip" \
    --java "$out/gen" --extra-packages "$(IFS=:; echo "${lib_packages[*]}")"

# Třídy R a všechny knihovny do jednoho classes.dex.
find "$out/gen" -name R.java > "$out/r-sources.txt"
javac --release 8 -nowarn -encoding UTF-8 -cp "$PLATFORM" -d "$out/r-classes" @"$out/r-sources.txt" 2>&1 \
    | { grep -v -e '^warning:' -e '^Note:' -e 'warnings\?$' || true; }
# Vlastní Java kód (packaging/android/java, aktivita SamarActivity) proti knihovnám a třídám R.
find packaging/android/java -name '*.java' > "$out/java-sources.txt"
javac --release 8 -nowarn -encoding UTF-8 -cp "$PLATFORM:$(IFS=:; echo "${jars[*]}")" -sourcepath "$out/gen" \
    -d "$out/r-classes" @"$out/java-sources.txt" 2>&1 | { grep -v -e '^warning:' -e '^Note:' -e 'warnings\?$' || true; }
(cd "$out/r-classes" && jar cf ../r.jar .)
mkdir -p "$out/dex"
"$BT/d8" --release --min-api 28 --lib "$PLATFORM" --output "$out/dex" "$out/r.jar" "${jars[@]}"
# Nativní knihovna musí být v APK nekomprimovaná (zipalign ji pak zarovná na stránku).
python3 - "$out/base.apk" "$out/lib/lib/arm64-v8a/libsamar_app.so" "$out"/dex/classes*.dex <<'PY'
import os, sys, zipfile
with zipfile.ZipFile(sys.argv[1], "a") as apk:
    apk.write(sys.argv[2], "lib/arm64-v8a/libsamar_app.so", compress_type=zipfile.ZIP_STORED)
    for dex in sys.argv[3:]:
        apk.write(dex, os.path.basename(dex), compress_type=zipfile.ZIP_DEFLATED)
PY
"$BT/zipalign" -f -p 4 "$out/base.apk" "$out/aligned.apk"
"$BT/apksigner" sign --ks "$KEYSTORE" --ks-key-alias "$ALIAS" --ks-pass "pass:$PASS" \
    --out "$out/samar.apk" "$out/aligned.apk"
"$BT/apksigner" verify "$out/samar.apk" && ls -la "$out/samar.apk"
