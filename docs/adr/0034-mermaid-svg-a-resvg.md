# 0034: Mermaid: vlastní parser a layout, výstup SVG, rastrování přes `resvg`

- **Stav:** Přijato
- **Datum:** 2026-11-23

## Kontext

ADR 0007 rozhodlo o nativním rendereru mermaid bez prohlížeče. Neřeší ale, *čím* se diagram
kreslí. `docs/ARCHITECTURE.md` původně počítal s kreslením přes Iced canvas, jenže na Iced smí
záviset jen `samar-app`, zatímco renderery žijí v `samar-render` (čistá logika bez UI). Issue 6.2
navíc chce export do SVG a PNG.

## Zvažované varianty

1. **Kreslit přímo do Iced canvasu** (vektorově, bez rastrování). Renderer by musel žít v `samar-app`,
   export do SVG/PNG by byl samostatná druhá cesta.
2. **Popis scény + dvě kreslicí cesty** (Iced a SVG): dvakrát tolik kódu a dvojí vzhled.
3. **Vlastní layout → SVG → `resvg` → obrázek** v `samar-render`, aplikace obrázek jen položí.

## Rozhodnutí

Varianta 3. `samar_render::mermaid`:

- **Parser a layout jsou vlastní**: každý typ diagramu má svůj parser (`flowchart`, `sequenceDiagram`,
  `classDiagram`, `erDiagram`, `C4*`, `architecture-beta`, `stateDiagram`, `pie`). Společné je
  předzpracování (front matter, `%%{init}%%`, komentáře `%%`) a layout orientovaných grafů
  (`layout.rs`, Sugiyama): odstranění cyklů, rozdělení do vrstev, dummy uzly pro dlouhé hrany
  a popisky (každá hrana je dlouhá dvě vrstvy, aby se do prostředka vešel popisek), barycentrické
  řazení s prohazováním a souřadnice isotonickou regresí (zachová pořadí a mezery).
  C4 se skládá do mřížky jako v mermaidu, `architecture-beta` do mřížky podle směrů hran.
- **Výstup je SVG** (`render_svg`). Šipky a značky jsou obyčejné cesty, ne `<marker>`, takže SVG
  vypadá stejně všude. Export do SVG je tedy jen uložení řetězce.
- **Rastrování** (`render_image`, `render_png`) dělá `resvg` s vestavěnou Liberation Sans. Stejné
  písmo se používá k měření textu (`ttf-parser`), takže rozměry uzlů sedí s tím, co se vykreslí.
- **Barvy z tématu** (`Theme`, výchozí AMOLED): text, čáry, výplň a obrys uzlů, zvýraznění
  a pozadí pod popisky hran. `themeVariables` z `%%{init}%%` (`primaryColor`, `primaryTextColor`,
  `primaryBorderColor`, `lineColor`, `fontSize`) je přepíšou; ostatní volby `theme` se ignorují,
  protože vzhled určuje téma aplikace.
- **Nepodporovaný typ** (gantt, mindmap, timeline, journey…) nebo chybný zápis vrátí chybu a editor
  ukáže zdroj jako kód.
- Modul `mermaid` je vypnutelný (ADR 0009), vypnutý ukazuje bloky jako kód.

## Důsledky

- Jedna kreslicí cesta pro editor i export, vzhled diagramu je všude stejný.
- `resvg` je už v závislostech (přes `typst-render`), přibývá jen jeho funkce `text`.
- Diagram je v editoru obrázek (ne vektor): vykresluje se ve dvojnásobném rozlišení a při zmenšení
  do šířky okna v odpovídajícím měřítku.
- Vlastní layout nedosahuje kvality dagre u velkých grafů (hrany se křížejí častěji, podgrafy
  se po rozložení jen obalí). Pro diagramy z vaultu (jednotky až desítky uzlů) to stačí;
  regresní testy hlídají, že se všechny vzorky z `fixtures/vault/Mermaid.md` vykreslí.
