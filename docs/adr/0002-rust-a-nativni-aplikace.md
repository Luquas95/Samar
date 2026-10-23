# 0002: Rust a nativní aplikace

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Obsidian je pomalý při startu. Autorův vault s 33 pluginy načítá ~41 MB JavaScriptu.
Cílem je plnohodnotná alternativa k Obsidianu, Joplinu nebo Notionu pro Linux (primárně)
a Android (sekundárně), která startuje okamžitě.

## Zvažované varianty

1. Electron (jako Obsidian, Joplin)
2. Tauri 2: Rust backend + webový frontend ve WebView
3. Nativní aplikace v Rustu
4. Nativní aplikace v C++/Qt

## Rozhodnutí

Varianta 3. Nativní UI bez webového runtime, Rust pro jádro i UI.

## Důsledky

- Rychlý start, nízká paměť, malá binárka, jeden jazyk.
- Bezpečnost paměti bez garbage collectoru.
- Nedostupné hotové webové knihovny (CodeMirror, mermaid.js, KaTeX, Excalidraw),
  takže editor a renderery píšeme sami (viz [0005](0005-vlastni-editor.md), [0007](0007-nativni-mermaid.md)).
- Uživatelské skripty nemají DOM a vrací popis UI (viz [0006](0006-quickjs-a-wasm.md)).
