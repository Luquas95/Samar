# 0005: Vlastní editor místo hotové komponenty

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Webové editory Markdownu stojí na CodeMirroru (Obsidian, Joplin, Zettlr) nebo ProseMirroru
(Notesnook). V nativním Rustu žádná hotová komponenta s Live Preview neexistuje.

## Zvažované varianty

1. Textový widget Iced (`text_editor`): jen prostý text, bez inline widgetů
2. Převzít editor ze Zedu: vázaný na GPUI
3. Vlastní editor: rope buffer + inkrementální parser + vlastní layout a kreslení

## Rozhodnutí

Varianta 3. Model editoru (`samar-editor`) je oddělený od UI, widget v `samar-app` ho jen kreslí.

## Důsledky

- Plná kontrola nad Live Preview, inline bloky, chováním klávesnice a výkonem.
- Je to největší a nejrizikovější část projektu, proto prototyp vzniká hned ve fázi 0.
- IME, výběr, undo, bidi a přístupnost musíme vyřešit sami.
