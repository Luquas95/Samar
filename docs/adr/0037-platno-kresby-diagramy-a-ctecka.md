# 0037: Plátno, kresby a diagramy jako dokumenty ve vaultu; čtečka PDF a EPUB s anotacemi v Markdownu

- **Stav:** Přijato
- **Datum:** 2026-11-25

## Kontext

Fáze 8 nahrazuje pluginy Canvas, Excalidraw, Diagrams (draw.io) a Annotator. Soubory `.canvas`,
`.excalidraw(.md)`, `.drawio(.svg)`, `.pdf` a `.epub` nejsou poznámky: nemají text k editaci, ale
patří do vaultu, ve stromu, v tabech a v odkazech. Kritérium fáze: 8 existujících kreseb Excalidraw
se otevře a dá se do nich kreslit.

## Zvažované varianty

1. **Jak se dokument otevře:** jako poznámka v editoru (JSON jako text), nebo **vlastní pohled v tabu**
   (jako Graf, ADR 0036) určený příponou souboru.
2. **Jedna scéna, nebo tři renderery:** Canvas, Excalidraw a draw.io mají jiné modely, ale kreslí totéž
   (obdélníky, elipsy, čáry, text). **Společná `Scene`** a jediné kreslení přes Iced `canvas` (ADR 0034).
3. **Ukládání:** tlačítko Uložit, nebo **uložit po každé úpravě** (atomický zápis, soubory jsou malé).
4. **PDF:** vlastní rasterizér, systémová knihovna (pdfium, poppler), nebo čistě Rustový **`hayro`**
   (už v závislostech přes typst, licence MIT/Apache-2.0).
5. **EPUB:** crate `epub` (GPL-3.0, nekompatibilní s licencí projektu), nebo **vlastní čtení ZIP + OPF + XHTML**.

## Rozhodnutí

- **`samar-canvas`** (bez UI): `Drawing` (společné rozhraní: scéna, přesun, změna velikosti, mazání, text,
  přidání prvku nástrojem, serializace) se třemi implementacemi.
  - **`CanvasDoc`** (JSON Canvas 1.0): karty textu, souborů a odkazů, skupiny a hrany se stranami a popisky.
  - **`ExcalidrawDoc`:** `.excalidraw` (JSON) a `.excalidraw.md` (plugin Excalidraw pro Obsidian). Čte
    `compressed-json` (LZ-String) i `json`, text prvků doplní ze sekce `## Text Elements`. Kreslí obdélník,
    elipsu, kosočtverec, čáru, šipku (s hroty), tah tužkou a text, včetně otočení a průhlednosti.
  - **`DrawIoDoc`:** `.drawio` (XML, diagram stlačený i nestlačený) a `.drawio.svg` (atribut `content`).
    Tvary (obdélník, zaoblený, elipsa, kosočtverec, text), hrany s ohyby, HTML popisky a vnořené tvary.
- **Bez ztráty dat:** dokument se drží jako `serde_json::Value` (Canvas, Excalidraw) nebo jako seznam atributů
  (draw.io), takže se pole, která Samar nezná, při uložení zachovají. Soubor `.excalidraw.md` si zachová
  hlavičku a sekci `Embedded Files`. Uložení vždy zapíše **čitelný** blok `json` (plugin čte oba bloky);
  stlačení zpět se nedělá. U `.drawio.svg` se přepíše jen `content`, obrázek v SVG zůstane starý do uložení
  v draw.io. Ostatní stránky draw.io se nemění.
- **Jednotná scéna:** `Scene` = seznam `Shape` (obdélník, elipsa, kosočtverec, cesta, text) s barvou, výplní,
  čárkováním, šipkami, otočením, průhledností a ohraničením pro zásah myší. Karty plátna ukazují úryvek poznámky
  (bez frontmatteru). Kresba s vlastním pozadím (Excalidraw, draw.io) ho dostane z dokumentu, plátno má barvy motivu.
- **Pohled** (`samar-app/src/app/docs.rs`, `docs_view.rs`): dokument se otevírá v tabu pod svou cestou;
  `Workspace::show` ho řadí k pseudo-pohledům (bez poznámky). Kamera (posun středním tlačítkem nebo tažením pozadí,
  kolečko přibližuje, „Celé“ přizpůsobí), výběr, přesun tažením, změna velikosti za pravý dolní roh, dvojklik
  upraví text nebo otevře soubor karty, nástroje Obdélník, Elipsa, Kosočtverec, Čára, Šipka, Tužka, Text
  a Skupina. Přesun se přichytává k mřížce (volba modulu). **Uložení po každé úpravě**, zpět a vpřed ze snímků
  zdrojového textu (100 kroků). Změna souboru z jiného programu se načte, pokud se liší od posledního zápisu.
- **Strom a index:** strom ukazuje i dokumenty (s příponou). `.excalidraw.md` **není poznámka**: nejde do
  seznamu poznámek ani do indexu (jeho JSON by zahltil hledání).
- **Bezpečnost:** `Vault::resolve_document` odmítne skryté složky, symbolické odkazy a cesty mimo vault
  (jako `resolve_note`); čtení do 256 MB. Rozbalování je omezené: LZ-String vlastním dekodérem s horní mezí
  výstupu (hotová knihovna ji nemá), deflate draw.io a ZIP EPUBu čtením s limitem. EPUB: nejvýš 5000 položek
  `spine`, každá jednou, a rozpočet rozbalených bajtů.
- **`samar-reader`** (bez UI): **PDF** přes `hayro` (strana → RGBA na vlákně pozadí, přiblížení 40–300 %, volitelné
  obrácení barev pro noční čtení); **EPUB** vlastním čtením ZIP, OPF (`spine`) a XHTML do bloků (nadpisy, odstavce,
  seznamy, citáty, kód); **anotace** v Markdownu.
- **Anotace:** poznámka `<soubor>.anotace.md` vedle dokumentu (`## Strana 3` / `## Kapitola 2`, citace jako
  `> …`, komentář pod ní, oddělené `---`). Je to obyčejný Markdown: hledá se, odkazuje a edituje i bez čtečky.
  Odstavec EPUBu se do citace vezme tlačítkem ✎; u PDF se citace píše ručně.
- Moduly `canvas`, `excalidraw`, `drawio` a `reader` (ADR 0009) s volbami (mřížka přichytávání, velikost písma EPUBu,
  obrácení barev PDF) a příkazy „Nové plátno“, „Nová kresba Excalidraw“, „Nový diagram draw.io“.

## Důsledky

- Kresby se kreslí čistě, **bez „ručního“ vzhledu** Excalidrawu (`roughness`); obrázky vložené do Excalidrawu
  a draw.io se ukazují jako přerušovaný rámeček. Zalamování textu karet je přibližné (odhad šířky znaku).
- draw.io: styly mimo základní (stíny, přechody, vlastní tvary jako válec) se zjednoduší na obdélník; hrany se vedou
  přímo nebo přes ohyby, ne automaticky ortogonálně.
- PDF: **bez výběru textu**, protože `hayro` text nevrací. Anotace PDF jsou proto poznámky ke straně s ručně
  psanou citací, ne zvýrazněné úseky. EPUB: bez obrázků a stylů, citace po odstavcích, ne po slovech.
- Odkazy `[[Plátno.canvas]]` ani `![[…]]` se zatím nerozpoznávají (dokument se otevře ze stromu a z karet);
  rychlý přepínač dokumenty nenabízí.
- Ovládání myší (výběr, tažení, změna velikosti, dvojklik, kreslení tužkou) a plynulost je třeba ověřit ručně
  ve skutečném okně (issue se štítkem `Test`).
