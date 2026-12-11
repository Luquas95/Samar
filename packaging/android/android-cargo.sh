#!/usr/bin/env bash
# Spustí cargo pro cíl aarch64-linux-android s překladačem a linkerem z Android NDK.
#
# Použití: packaging/android/android-cargo.sh <příkaz cargo> [volby…]
#          packaging/android/android-cargo.sh --llvm   (jen vypíše složku LLVM z nalezeného NDK)
#   např. packaging/android/android-cargo.sh clippy --lib -p samar-app -- -D warnings
#         packaging/android/android-cargo.sh build --release --lib -p samar-app
#
# Proměnné:
#   ANDROID_NDK_HOME  cesta k NDK; výchozí ANDROID_NDK_ROOT, jinak nejnovější $ANDROID_HOME/ndk/*
#   ANDROID_HOME      Android SDK (výchozí ~/Android/Sdk)
#   ANDROID_API       minimální API pro překladač (výchozí 28 = minSdk v AndroidManifest.xml)
#
# Rust potřebuje std pro cíl: `rustup target add aarch64-linux-android`.
set -euo pipefail

TARGET=aarch64-linux-android
API="${ANDROID_API:-28}"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"

ndk="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
if [ -z "$ndk" ] && [ -d "$SDK/ndk" ]; then
    ndk="$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -1)"
fi
if [ -z "$ndk" ] || [ ! -d "$ndk" ]; then
    echo "android-cargo.sh: NDK nenalezeno. Nastav ANDROID_NDK_HOME nebo nainstaluj NDK do \$ANDROID_HOME/ndk" >&2
    echo "  (sdkmanager \"ndk;28.2.13676358\")." >&2
    exit 1
fi

case "$(uname -s)" in
    Linux) host=linux-x86_64 ;;
    Darwin) host=darwin-x86_64 ;;
    *) echo "android-cargo.sh: nepodporovaný hostitel $(uname -s)" >&2; exit 1 ;;
esac
llvm="$ndk/toolchains/llvm/prebuilt/$host"
if [ ! -x "$llvm/bin/clang" ]; then
    echo "android-cargo.sh: v $ndk chybí toolchains/llvm/prebuilt/$host (je to NDK r23 nebo novější?)" >&2
    exit 1
fi

if [ "${1:-}" = "--llvm" ]; then
    echo "$llvm"
    exit 0
fi

if command -v rustup >/dev/null 2>&1 && ! grep -qx "$TARGET" <<<"$(rustup target list --installed)"; then
    echo "android-cargo.sh: chybí std pro $TARGET, spusť: rustup target add $TARGET" >&2
    exit 1
fi

cc="$llvm/bin/${TARGET}${API}-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$cc"
export CC_aarch64_linux_android="$cc"
export CXX_aarch64_linux_android="$cc++"
export AR_aarch64_linux_android="$llvm/bin/llvm-ar"
export RANLIB_aarch64_linux_android="$llvm/bin/llvm-ranlib"
# Vazby rquickjs-sys generuje bindgen s libclang z NDK proti sysrootu Androidu.
export LIBCLANG_PATH="$llvm/lib"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--target=${TARGET}${API} --sysroot=$llvm/sysroot"
export ANDROID_NDK_HOME="$ndk"

cmd="${1:?Použití: android-cargo.sh <příkaz cargo> [volby…]}"
shift
exec cargo "$cmd" --target "$TARGET" "$@"
