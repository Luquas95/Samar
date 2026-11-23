# 0034: Mermaid: vlastní parser a layout, scéna kreslená přes Iced canvas, export SVG a PNG

- **Stav:** Přijato
- **Datum:** 2026-11-23

## Kontext

ADR 0007 rozhodlo o nativním rendereru mermaid bez prohlížeče a `docs/ARCHITECTURE.md` počítá
s kreslením přes Iced canvas. Na Iced ale smí záviset jen `samar-app`, zatímco renderery žijí
v `samar-render` (čistá logika bez UI). Issue 6.2 navíc chce export do SVG a PNG.

## Zvažované varianty

1. **Renderer vrací popis scény, editor ji kreslí přes Iced canvas**, export SVG vznikne
   serializací téže scény.
2. Renderer vrací SVG a ten se rastruje do obrázku (`resvg`) i pro editor.
3. Vlastní rozhraní kreslení implementované zvlášť pro Iced a pro SVG.

## Rozhodnutí

Varianta 1 (původní verze tohoto ADR zvolila variantu 2, ta byla zamítnuta jako odchylka od
ADR 0007). `samar_render::mermaid`:

- **Parser a layout jsou vlastní**: každý typ diagramu má svůj parser (`flowchart`, `sequenceDiagram`,
  `classDiagram`, `erDiagram`, `C4*`, `architecture-beta`, `stateDiagram`, `pie`, `gantt`, `timeline`, `mindmap`). Společné je
  předzpracování (front matter, `%%{init}%%`, komentáře) a layout orientovaných grafů
  (`layout.rs`, Sugiyama): odstranění cyklů, rozdělení do vrstev, dummy uzly pro dlouhé hrany
  a popisky (každá hrana je dlouhá dvě vrstvy, aby se do prostředka vešel popisek), barycentrické
  řazení s prohazováním a souřadnice isotonickou regresí (zachová pořadí a mezery).
  C4 se skládá do mřížky jako v mermaidu, `architecture-beta` do mřížky podle směrů hran.
- **Výstupem je `Scene`**: seznam prvků (`Prim`: obdélník, elipsa, polygon, cesta, čára, text).
  Oblouky a kvadratické křivky se při tvorbě převedou na kubické (`parse_path`).
- **Editor kreslí scénu přes Iced canvas** (`samar-app/src/editor_view/diagram_cache.rs`): z prvků
  se skládá `canvas::Frame`, geometrie se drží v `canvas::Cache`. Text se kreslí písmem
  Liberation Sans, stejným, kterým renderer měří rozměry uzlů (`ttf-parser`).
- **Export**: `Scene::to_svg` (`render_svg`) je serializace téže scény; PNG (`render_png`)
  vznikne rastrováním tohoto SVG přes `resvg` a používá se jen při exportu.
- **Barvy z tématu** (`Theme`, výchozí AMOLED). `themeVariables` z `%%{init}%%` (`primaryColor`,
  `primaryTextColor`, `primaryBorderColor`, `lineColor`, `fontSize`) je přepíšou; ostatní volby
  `theme` se ignorují, protože vzhled určuje téma aplikace.
- **Nepodporovaný typ** (journey, gitGraph, quadrantChart, sankey…) nebo chybný zápis vrátí chybu a editor
  ukáže zdroj jako kód.
- Modul `mermaid` je vypínatelný (ADR 0009), vypnutý ukazuje bloky jako kód.

## Důsledky

- Diagram v editoru je vektorový a ostrý v každém měřítku, bez textur a bez rastrování.
- Přibývá funkce `canvas` v Icedu (tesselátor `lyon`) a `resvg` zůstává kvůli exportu do PNG
  (už je v závislostech přes `typst-render`).
- Vlastní layout nedosahuje kvality dagre u velkých grafů (hrany se křížejí častěji, podgrafy
  se po rozložení jen obalí). Pro diagramy z vaultu (jednotky až desítky uzlů) to stačí;
  regresní testy hlídají, že se všechny vzorky z `fixtures/vault/Mermaid.md` vykreslí.
