# 0007: Nativní renderer mermaid

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Mermaid je v autorově vaultu nejpoužívanější blok (306×): flowchart, sequence, class, ER,
architecture-beta a C4. Mermaid.js potřebuje prohlížeč a DOM.

## Zvažované varianty

1. Vlastní parser a layout v Rustu, kreslení nativně
2. mermaid.js v JS enginu s podvrženým DOM, SVG přes resvg
3. Skrytý WebView jen pro převod na SVG

## Rozhodnutí

Varianta 1, bez závislosti na prohlížeči. Typy se implementují podle četnosti použití.

## Důsledky

- Konzistentní AMOLED vzhled, rychlé vykreslení, žádný webový runtime.
- Velký objem práce, hlavně layout grafů (Sugiyama). Do dokončení se nepodporované typy
  zobrazí jako zdrojový kód.
- Regresní testy proti vzorkům v `fixtures/vault/Mermaid.md`.
