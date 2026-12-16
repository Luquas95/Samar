# 0046: Export poznámky do PDF a HTML přes typst a pulldown-cmark, tisk přes PDF

- **Stav:** Přijato (2026-12-16)
- **Datum:** 2026-12-16
- **Souvisí:** [0009](0009-vestavene-moduly.md), [0033](0033-matematika-typst-a-mitex.md), [0044](0044-prilohy-schranka-a-pretazeni.md), issue #219

## Kontext

Samar uměl exportovat jen diagram mermaid. Obsidian umí poznámku vytisknout, uložit do PDF
a zkopírovat jako HTML (#219). Bylo potřeba rozhodnout, čím poznámku vysázet.

Možnosti:

- **HTML a PDF z něj přes prohlížeč** (WebView, headless Chromium): Samar žádný prohlížeč nemá
  a nechce ho přibalovat (ADR 0002).
- **Vlastní sazba přes cosmic-text do PDF** (`printpdf`): stránkování, tabulky, poznámky pod čarou
  a dělení slov by se psaly znovu.
- **typst**: Samar ho už má kvůli vzorcům (ADR 0033), umí stránky, tabulky, poznámky pod čarou,
  obrázky (PNG, JPEG, GIF, WebP, SVG) i matematiku. Chybí jen výstup do PDF, crate `typst-pdf`
  (Apache-2.0, ve stejné verzi 0.15.1 jako typst, závislosti MIT/Apache).
- **HTML** umí `pulldown-cmark`, který už je závislostí `samar-md` (feature `html`).

## Rozhodnutí

1. Export žije v `samar-render::export`. Obě cesty začínají stejně:
   - z textu se odstraní komentáře `%% %%`;
   - hlavičky calloutů se označí;
   - `pulldown-cmark` z toho udělá proud událostí s tabulkami, úkoly, poznámkami pod čarou,
     přeškrtnutím, matematikou a wikilinky;
   - frontmatter se vynechá;
   - `==zvýraznění==` se převede na `<mark>`.
2. **HTML** vzniká z událostí přes `pulldown_cmark::html`:
   - callouty jsou `<div class="callout">`, wikilinky zvýrazněný text;
   - mermaid je vložené SVG ve světlém tématu, vzorce jsou PNG z typstu;
   - obrázky z vaultu jsou `data:` URI.
   - Výsledkem je jeden soubor bez dalších závislostí, který funguje i vložený do e-mailu.
   - Export do souboru má světlý styl pro čtení a tisk. „Kopírovat jako HTML“ dá do schránky
     fragment jako `text/html` přes `wl-copy` nebo `xclip` (schránka Iced umí jen text, stejně
     jako v ADR 0044).
3. **PDF** vzniká převodem událostí na zdroj typstu:
   - Text poznámky jde do zdroje jen jako řetězcové literály (`#"…"`), takže žádný znak z poznámky
     nezmění sazbu.
   - Obrázky a diagramy jsou virtuální soubory světa typstu, typst sám nic z disku nečte.
   - Obrázky hledá aplikace stejně jako editor (`Vault::find_file`, jen uvnitř vaultu). Obrázky
     z internetu se nestahují a zůstane jen jejich název.
   - Fonty jsou vestavěné (`typst-assets`), papír A4.
4. **HTML z poznámky** se do exportu nepřenese: kromě `<br>` se vypíše jako text, takže
   `<script>` ani atributy `on…` v exportovaném souboru ani ve schránce nic nespustí. Odkazy
   zůstanou odkazy jen s kotvou, relativní cestou nebo schématem `http`, `https`, `mailto`,
   `tel` a `ftp`; `javascript:`, `data:`, `file:` a vlastní schémata jsou jen text (v HTML i PDF).
5. **Tisk** vytvoří PDF v novém souboru jen pro uživatele (`XDG_RUNTIME_DIR`, jinak dočasná
   složka; vzniká výhradně s právy 0600) a otevře ho v systémovém prohlížeči PDF, odkud jde
   vytisknout. Samar nemá vlastní tiskový dialog a neposílá nic na tiskárnu bez potvrzení.
6. Všechno je modul `export` (Cargo feature `export`). Příkazy jsou `export-pdf`, `export-html`,
   `copy-html` a `print-note`, v paletě i v mapě kláves, bez výchozí zkratky (Ctrl+P je paleta).

## Důsledky

- Přibude `typst-pdf` a jeho závislosti (`krilla`, `pdf-writer`, `subsetter`…). Sestavení se
  prodlouží, verze existujících crates se nemění.
- Emoji a písma mimo `typst-assets` (Libertinus Serif, New Computer Modern, DejaVu Sans Mono)
  se v PDF nevykreslí.
- Vložené poznámky (`![[Poznámka]]`) se nerozbalují, zůstane jejich název. Bloky `samar-js`,
  Excalidraw, draw.io a kanban jsou v exportu jako kód nebo text.
- Na Androidu chybí dialog pro uložení a `wl-copy`. Export do souboru se tam zatím neuloží
  a kopírování jako HTML ohlásí, že není k dispozici.
