#!/usr/bin/env bash
# Sestaví AppImage Samaru. NEZKOUŠENO: potřebuje `linuxdeploy` (https://github.com/linuxdeploy/linuxdeploy)
# v PATH nebo ve proměnné LINUXDEPLOY. Volání z kořene repozitáře:  packaging/appimage/build.sh
# Výsledek: Samar-x86_64.AppImage v kořeni. Podle CLAUDE.md pouštěj cargo přes cargo-limited.sh.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build --profile dist --locked -p samar-app
app=target/AppDir
rm -rf "$app"
install -Dm755 target/dist/samar "$app/usr/bin/samar"
install -Dm644 packaging/samar.desktop "$app/usr/share/applications/samar.desktop"
# Ikona: logo 256×256 (assets/logo/export.sh ho kopíruje sem).
install -Dm644 packaging/appimage/samar.png "$app/usr/share/icons/hicolor/256x256/apps/samar.png"
"${LINUXDEPLOY:-linuxdeploy}" --appdir "$app" --desktop-file packaging/samar.desktop --output appimage
