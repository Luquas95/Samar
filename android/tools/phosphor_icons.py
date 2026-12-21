#!/usr/bin/env python3
"""Převede ikony Phosphor (licence MIT) na vector drawables skinu tématu UFO (issue #303).

Použití (ikony z repozitáře phosphor-icons/core, větev main, verze 2.1.1, váha regular):

    for n in planet binoculars rocket-launch moon-stars flying-saucer gear-six; do
        curl -sfLO https://raw.githubusercontent.com/phosphor-icons/core/main/assets/regular/$n.svg
    done
    python3 -I android/tools/phosphor_icons.py . android/app/src/main/res/drawable

Soubory `assets/regular` mají jednu vyplněnou cestu na mřížce 256 × 256; drawable ji kreslí
černě a barvu dává `Icon(tint)` z tématu. Přibalují se jen ikony z ICONS.
"""

import os
import sys
import xml.etree.ElementTree as ET

VERSION = "2.1.1"

# Název drawable → název ikony v Phosphor.
ICONS = {
    "ic_phosphor_planet": "planet",
    "ic_phosphor_binoculars": "binoculars",
    "ic_phosphor_rocket_launch": "rocket-launch",
    "ic_phosphor_moon_stars": "moon-stars",
    "ic_phosphor_flying_saucer": "flying-saucer",
    "ic_phosphor_gear_six": "gear-six",
}

SVG = "{http://www.w3.org/2000/svg}"

TEMPLATE = """<?xml version="1.0" encoding="utf-8"?>
<!-- Vygenerováno skriptem android/tools/phosphor_icons.py z Phosphor {version} ({name}, regular).
     Ikony Phosphor (https://phosphoricons.com), licence MIT, text v assets/licenses/LICENSE-Phosphor.txt. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="256"
    android:viewportHeight="256">
{paths}
</vector>
"""


def paths_of(svg_path: str) -> list[str]:
    root = ET.parse(svg_path).getroot()
    if root.get("viewBox") != "0 0 256 256":
        raise SystemExit(f"{svg_path}: nečekaný viewBox {root.get('viewBox')}")
    found = [element.get("d") for element in root.iter(f"{SVG}path")]
    if not found or any(d is None for d in found):
        raise SystemExit(f"{svg_path}: chybí cesta")
    return [d for d in found if d]


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("použití: phosphor_icons.py SLOŽKA_SVG SLOŽKA_DRAWABLE")
    source, target = sys.argv[1], sys.argv[2]
    for drawable, name in ICONS.items():
        paths = "\n".join(
            f'    <path\n        android:fillColor="#FF000000"\n        android:pathData="{d}" />'
            for d in paths_of(os.path.join(source, f"{name}.svg"))
        )
        with open(os.path.join(target, f"{drawable}.xml"), "w", encoding="utf-8") as out:
            out.write(TEMPLATE.format(version=VERSION, name=name, paths=paths))


if __name__ == "__main__":
    main()
