# 0036: Graf odkazů a radar: čistá crate `samar-graph`, silové rozložení s mřížkou, kreslení přes Iced canvas

- **Stav:** Přijato
- **Datum:** 2026-11-24

## Kontext

Fáze 7 nahrazuje pluginy Graph, Juggl a Radar. Cíl: graf vaultu plynulý (60 fps) i při 1000 uzlech.

## Zvažované varianty

1. **Rozložení:** naivní odpuzování všech dvojic O(n²), Barnes-Hut, nebo **mřížka s dosahem odpuzování**
   (jen blízké páry). Pro 1000 uzlů dá n² milion párů na snímek; mřížka je O(n + hrany).
2. **Kreslení:** dekorace editoru (obdélníky), obrázek přes tiny-skia, nebo **Iced `canvas`** (ADR 0034).
   Canvas má `Cache`, takže klidný graf se nepřekresluje a hrany i uzly jedné barvy jsou jedna cesta.
3. **Kde žije logika:** v `samar-app` (UI), nebo **v nové crate bez UI**, jako ostatní renderery.

## Rozhodnutí

- **`samar-graph`** (bez Iced): `Graph` (neorientované hrany, bez smyček a duplicit), filtry
  (složka, tag s podtagy, název, osamělé), lokální graf z jednoho i víc středů (rozbalování sousedů),
  skupiny barev (první tag, první složka), silové `Layout` a `radar`. Test kroku 1000 uzlů běží i v debug
  sestavení pod 16 ms.
- **Rozložení:** odpuzování jen v dosahu `cutoff` přes mřížku (spojové seznamy, bez alokací na krok),
  pružiny na hranách, slabá gravitace, tlumení a omezení rychlosti. `settled()` zastaví animaci, pak se
  nepřekresluje nic. Tažený uzel je přichycený (`pin`). Polohy známých uzlů se při změně filtru a rozbalení
  zachovají, nové vznikají u souseda (`Layout::seeded`).
- **Data:** `Index::link_pairs` (rozpoznané odkazy mezi poznámkami) a `Index::pages` (tagy a vlastnosti)
  přes `Lookup::LinkPairs` a `Lookup::Pages`; graf se obnoví po přeindexování, je-li jeho tab otevřený.
- **Pohled** (`samar-app/src/app/graph.rs`): tab `:graf` s režimy Globální, Lokální a Radar. Kamera (posun,
  přiblížení kolem kurzoru), tažení uzlů, klik otevře poznámku, pravé tlačítko rozbalí sousedy (Juggl).
  Časovač 16 ms běží jen při pohybu rozložení.
- **Radar:** výseče podle tématu (vlastnost `topic`, jinak první tag), kruhy podle priority
  (`high|medium|low`, `1`–`3`, jinak „bez priority“); názvy vlastností jdou změnit v nastavení.
- **Stylování** (Juggl): volby modulu `graph` v Nastavení: barvy podle tagu, složky nebo nic, velikost uzlů,
  popisky, hloubka lokálního grafu a vlastnosti radaru. Barvy skupin jsou pevná paleta k tmavému tématu.
- Modul `graph` (ADR 0009), příkaz „Graf: odkazy, lokální graf a radar“ (`Ctrl+Shift+G`).

## Důsledky

- Popisky se v hustém středu grafu mohou překrývat (nejvýš 120 najednou, jen při přiblížení ≥ 0,8).
- Žádné vlastní styly uzlů podle pravidel (jako CSS v Jugglu); styl je daný volbami.
- Ovládání myší a plynulost na skutečném displeji je třeba ověřit ručně (issue s štítkem `Test`).
