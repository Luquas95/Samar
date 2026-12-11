#!/usr/bin/env bash
# Spustí izolovaný headless Sway pro ruční test GUI a přeloží vptr (virtuální ukazatel).
# Okna v něm nezasahují do plochy uživatele a vstup jde jen do nich.
#
#   eval "$(tools/gui-test/headless.sh)"   # nastaví XDG_RUNTIME_DIR, WAYLAND_DISPLAY, SWAYSOCK, VP
#
# Potřebuje sway, grim, wtype, gcc a wayland-scanner. XML protokolu se bere z registru cargo
# (crate wayland-protocols-wlr, závislost iced).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=${GUI_TEST_DIR:-$(mktemp -d)}
mkdir -p "$dir/run" && chmod 700 "$dir/run"

xml=$(find "${CARGO_HOME:-$HOME/.cargo}/registry/src" -name wlr-virtual-pointer-unstable-v1.xml 2>/dev/null | sort | tail -1)
[ -n "$xml" ] || { echo "chybí wlr-virtual-pointer-unstable-v1.xml (cargo fetch)" >&2; exit 1; }
if [ ! -x "$dir/vptr" ]; then
  wayland-scanner client-header "$xml" "$dir/vp.h"
  wayland-scanner private-code "$xml" "$dir/vp.c"
  gcc -O1 -I"$dir" -o "$dir/vptr" "$here/vptr.c" "$dir/vp.c" -lwayland-client
fi

printf 'output HEADLESS-1 resolution 1600x1000 scale 1\ndefault_border none\n' > "$dir/sway.conf"
XDG_RUNTIME_DIR="$dir/run" WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 \
  sway -c "$dir/sway.conf" > "$dir/sway.log" 2>&1 &
for _ in $(seq 50); do ls "$dir/run"/sway-ipc.*.sock >/dev/null 2>&1 && break; sleep 0.1; done

echo "export XDG_RUNTIME_DIR='$dir/run' WAYLAND_DISPLAY=wayland-1"
echo "export SWAYSOCK=\$(ls '$dir/run'/sway-ipc.*.sock) VP='$dir/vptr'"
