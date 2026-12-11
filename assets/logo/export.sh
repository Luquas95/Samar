#!/usr/bin/env bash
# Vygeneruje PNG loga z SVG (potřebuje `resvg`). Volání z kořene repozitáře:  assets/logo/export.sh
# 16 a 32 px jsou ze zjednodušené verze (samar-small.svg), větší z plné (samar.svg).
set -euo pipefail
cd "$(dirname "$0")"
mkdir -p png
for size in 16 32; do resvg -w "$size" samar-small.svg "png/samar-$size.png"; done
for size in 48 64 128 256 512; do resvg -w "$size" samar.svg "png/samar-$size.png"; done
cp png/samar-256.png ../../packaging/appimage/samar.png
# Android: popředí adaptivní ikony 432 × 432 (xxxhdpi), logo 216 px, aby se i vzdálená vlnka vešla do kruhu bezpečné zóny (66/108).
out=../../packaging/android/res/mipmap-xxxhdpi
mkdir -p "$out"
tmp=$(mktemp --suffix=.png)
resvg -w 216 samar.svg "$tmp"
magick "$tmp" -background none -gravity center -extent 432x432 "$out/ic_launcher_popredi.png"
rm "$tmp"
