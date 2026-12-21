#!/usr/bin/env python3
"""Vygeneruje `ui/theme/Lucide.kt` z balíčku lucide-static (ikony Lucide, licence ISC).

Použití:

    curl -LO https://registry.npmjs.org/lucide-static/-/lucide-static-1.94.0.tgz
    tar xzf lucide-static-1.94.0.tgz
    python3 -I android/tools/lucide_icons.py package/icons \
        android/app/src/main/java/io/github/luquas95/samar/ui/theme/Lucide.kt

Přibalují se jen ikony z ICONS (název v Kotlinu, název v Lucide). Tvary se převádějí na cesty
(`circle`, `rect`, `line`, `polyline`, `ellipse` → `path`), tah 2, zakulacené konce, bez výplně;
barvu dává `Icon(tint)` z tématu.
"""

import json
import os
import sys
import xml.etree.ElementTree as ET

VERSION = "1.94.0"

# Název v Kotlinu → název ikony v Lucide.
ICONS = {
    # Panel
    "PanelLeft": "panel-left",
    "PanelLeftClose": "panel-left-close",
    "PanelLeftOpen": "panel-left-open",
    "House": "house",
    "Search": "search",
    "CircleCheck": "circle-check",
    "Calendar": "calendar",
    "Blocks": "blocks",
    "Settings": "settings",
    "Trash": "trash",
    "FolderOpen": "folder-open",
    "Folder": "folder",
    "FolderPlus": "folder-plus",
    "FolderInput": "folder-input",
    "FilePlus": "file-plus",
    "FileText": "file-text",
    "File": "file",
    "FileSearch": "file-search",
    "Image": "image",
    "HardDrive": "hard-drive",
    "Palette": "palette",
    # Obecné
    "ArrowLeft": "arrow-left",
    "X": "x",
    "CircleX": "circle-x",
    "TriangleAlert": "triangle-exclamation-point",
    "RefreshCw": "refresh-cw",
    "ChevronDown": "chevron-down",
    "ChevronUp": "chevron-up",
    "ChevronRight": "chevron-right",
    "ChevronLeft": "chevron-left",
    "History": "history",
    "EllipsisVertical": "ellipsis-vertical",
    "Pencil": "pencil",
    "List": "list",
    "Wrench": "wrench",
    "Plus": "plus",
    "Terminal": "square-terminal",
    "Tag": "tag",
    "ArrowUpDown": "arrow-up-down",
    "Star": "star",
    "Lock": "lock",
    "Info": "info",
    "Check": "check",
    "Eye": "eye",
    # Editor
    "Undo": "undo-2",
    "Redo": "redo-2",
    "ListTree": "list-tree",
    "Heading": "heading",
    "SquareCheck": "square-check",
    "Table": "table",
    "Strikethrough": "strikethrough",
    "IndentDecrease": "list-indent-decrease",
    "IndentIncrease": "list-indent-increase",
    "ListOrdered": "list-ordered",
    "Link": "link",
    "Italic": "italic",
    "Bold": "bold",
    "Sigma": "sigma",
    "Code": "code",
    # Callouty (stejné ikony jako Obsidian)
    "Flame": "flame",
    "CircleHelp": "circle-question-mark",
    "Zap": "zap",
    "Bug": "bug",
    "Quote": "quote",
    "ClipboardList": "clipboard-list",
}


def num(value: str) -> float:
    return float(value)


def fmt(value: float) -> str:
    text = f"{value:.3f}".rstrip("0").rstrip(".")
    return text if text not in ("", "-0") else "0"


def shape_to_path(tag: str, attrs: dict) -> str:
    if tag == "path":
        return attrs["d"]
    if tag == "circle":
        cx, cy, r = num(attrs["cx"]), num(attrs["cy"]), num(attrs["r"])
        return (
            f"M{fmt(cx - r)} {fmt(cy)}a{fmt(r)} {fmt(r)} 0 1 0 {fmt(2 * r)} 0"
            f"a{fmt(r)} {fmt(r)} 0 1 0 {fmt(-2 * r)} 0"
        )
    if tag == "ellipse":
        cx, cy = num(attrs["cx"]), num(attrs["cy"])
        rx, ry = num(attrs["rx"]), num(attrs["ry"])
        return (
            f"M{fmt(cx - rx)} {fmt(cy)}a{fmt(rx)} {fmt(ry)} 0 1 0 {fmt(2 * rx)} 0"
            f"a{fmt(rx)} {fmt(ry)} 0 1 0 {fmt(-2 * rx)} 0"
        )
    if tag == "line":
        return (
            f"M{fmt(num(attrs['x1']))} {fmt(num(attrs['y1']))}"
            f"L{fmt(num(attrs['x2']))} {fmt(num(attrs['y2']))}"
        )
    if tag == "polyline":
        points = attrs["points"].replace(",", " ").split()
        pairs = [f"{points[i]} {points[i + 1]}" for i in range(0, len(points), 2)]
        return "M" + "L".join(pairs)
    if tag == "rect":
        x, y = num(attrs.get("x", "0")), num(attrs.get("y", "0"))
        w, h = num(attrs["width"]), num(attrs["height"])
        rx = num(attrs.get("rx", attrs.get("ry", "0")))
        ry = num(attrs.get("ry", attrs.get("rx", "0")))
        if rx <= 0:
            return f"M{fmt(x)} {fmt(y)}h{fmt(w)}v{fmt(h)}h{fmt(-w)}z"
        rx, ry = min(rx, w / 2), min(ry, h / 2)
        return (
            f"M{fmt(x + rx)} {fmt(y)}h{fmt(w - 2 * rx)}"
            f"a{fmt(rx)} {fmt(ry)} 0 0 1 {fmt(rx)} {fmt(ry)}v{fmt(h - 2 * ry)}"
            f"a{fmt(rx)} {fmt(ry)} 0 0 1 {fmt(-rx)} {fmt(ry)}h{fmt(-(w - 2 * rx))}"
            f"a{fmt(rx)} {fmt(ry)} 0 0 1 {fmt(-rx)} {fmt(-ry)}v{fmt(-(h - 2 * ry))}"
            f"a{fmt(rx)} {fmt(ry)} 0 0 1 {fmt(rx)} {fmt(-ry)}z"
        )
    raise ValueError(f"Neznámý tvar {tag}")


def main() -> None:
    folder = sys.argv[1]
    out = [
        "// Vygenerováno skriptem android/tools/lucide_icons.py z lucide-static "
        f"{VERSION}. Neupravovat ručně.",
        "// Ikony Lucide (https://lucide.dev), licence ISC, text v assets/licenses/LICENSE-Lucide.txt.",
        "package io.github.luquas95.samar.ui.theme",
        "",
        "import androidx.compose.ui.graphics.vector.ImageVector",
        "",
        "/** Přibalené ikony Lucide (tah 2 na mřížce 24 × 24, barvu dává `Icon(tint)`). */",
        "object Lucide {",
    ]
    for kotlin, name in ICONS.items():
        file = os.path.join(folder, f"{name}.svg")
        if not os.path.isfile(file):
            raise SystemExit(f"Ikona {name} v lucide-static {VERSION} není")
        root = ET.parse(file).getroot()
        paths = [shape_to_path(child.tag.split("}")[-1], child.attrib) for child in root]
        args = ", ".join(json.dumps(p) for p in paths)
        out.append(f"    /** `{name}` */")
        out.append(f'    val {kotlin}: ImageVector by lazy {{ lucideIcon("{kotlin}", {args}) }}')
        out.append("")
    if out[-1] == "":
        out.pop()
    out.append("}")
    text = "\n".join(out) + "\n"
    if len(sys.argv) > 2:
        open(sys.argv[2], "w", encoding="utf-8").write(text)
    else:
        sys.stdout.write(text)


if __name__ == "__main__":
    main()
