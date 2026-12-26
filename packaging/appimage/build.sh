#!/usr/bin/env bash
# Sestaví AppImage Samaru. Volání z kořene repozitáře:  packaging/appimage/build.sh
# Potřebuje `linuxdeploy` (https://github.com/linuxdeploy/linuxdeploy) v PATH nebo v proměnné
# LINUXDEPLOY. Bez FUSE (kontejner, CI) nastav APPIMAGE_EXTRACT_AND_RUN=1.
# Výsledek: Samar-x86_64.AppImage v kořeni.
#
# AppImage poběží jen na systémech s glibc stejnou nebo novější, než má stroj, kde se sestavil
# (z Archu vyjde GLIBC_2.44). Pro distribuci se proto sestavuje v CI na Ubuntu 22.04
# (glibc 2.35), workflow `.github/workflows/appimage.yml`.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --profile dist --locked -p samar-app
app=target/AppDir
rm -rf "$app"
install -Dm755 target/dist/samar "$app/usr/bin/samar"
install -Dm644 packaging/samar.desktop "$app/usr/share/applications/samar.desktop"
# Ikona: logo 256×256 (assets/logo/export.sh ho kopíruje sem).
install -Dm644 packaging/appimage/samar.png "$app/usr/share/icons/hicolor/256x256/apps/samar.png"
# Slovníky kontroly pravopisu (cs_CZ, en_US), jejich původ a licence.
install -Dm644 -t "$app/usr/share/samar/dictionaries" assets/dictionaries/*.aff assets/dictionaries/*.dic
install -Dm644 -t "$app/usr/share/licenses/samar/dictionaries" assets/dictionaries/*.txt assets/dictionaries/*.md
"${LINUXDEPLOY:-linuxdeploy}" --appdir "$app" --desktop-file packaging/samar.desktop --output appimage
