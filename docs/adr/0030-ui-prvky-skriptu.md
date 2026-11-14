# 0030: UI prvky skriptů: popis uzlů z JS, pevné výšky, kresba dekoracemi editoru, grafy přes tiny-skia, tlačítka znovuspuštěním skriptu

- **Stav:** Přijato
- **Datum:** 2026-11-14

## Kontext

Issue 5.2 chce nativní UI prvky pro skripty (`ui.table`, `ui.list`, `ui.grid`, `ui.card`,
`ui.link`, `ui.header`, `ui.input`, `ui.button`, `ui.progress` s barvou podle hodnoty,
`ui.heatmap`, `ui.chart` sloupcový, čárový a koláčový). Skript nemá DOM (ADR 0029): vrací popis,
který Samar vykreslí. Bloky v editoru jsou součást sazby (ADR 0012): úvodní ohrada si rezervuje
výšku a widget kreslí dekorace.

## Zvažované varianty

1. **Kde prvky žijí:** skutečné widgety Icedu nad editorem (překryv), nebo **dekorace editoru**
   (text, plochy, obrázky a klikací místa v sazbě).
2. **Výška bloku:** podle šířky (zalamování), nebo **pevná výška každého uzlu** (šířka se dělí
   až při kresbě).
3. **Grafy:** obdélníky z dekorací, nebo **obrázek** vykreslený knihovnou tiny-skia
   (už v závislostech přes Iced, BSD-3).
4. **Obsluha tlačítek:** držet runtime skriptu naživu mezi kliky, nebo **spustit skript znovu
   s pořadím tlačítka** a jeho obsluhu zavolat po vykreslení.

## Rozhodnutí

- **Dekorace** (varianta 1b): uzly `samar_script::Node` (text s odkazy, nadpis, seznam, tabulka,
  karta, mřížka, průběh, heatmapa, graf, pole, tlačítko) rozvrhne `editor_view/state/script_ui.rs`
  do nových dekorací `Decor::Text` (měřítko, tučně, zarovnání), `Fill` (tón nebo barva),
  `Picture` (graf) a `Hit` (klikací místo). Blok se kreslí, i když jeho začátek odjel nad okno.
  Šířky textů se měří přes cosmic-text při převzetí výsledků a drží v cache.
- **Pevné výšky** (varianta 2b, `syntax::node_height`): text a průběh jeden řádek, tabulka řádek
  na záznam, karta podle počtu řádků, heatmapa 7 řádků buněk, graf 180 px a popisky. Dlouhý text
  se ořízne, nezalamuje se; tabulka širší než editor zúží sloupce poměrně.
- **Grafy přes tiny-skia** (varianta 3b): sloupce (i víc řad vedle sebe), čáry s body, výseče;
  popisky os, maximum a legenda jsou text editoru. Obrázky jsou v cache podle obsahu a velikosti.
  Barvy řad jsou pevná paleta k tmavému tématu. Heatmapa: posledních nejvýš 53 týdnů do nejnovějšího
  data, 4 stupně barvy podle maxima.
- **Průběh**: barva podle hodnoty (pod 1/3 chyba, pod 2/3 varování, jinak zvýraznění), nebo
  `color` (název tónu nebo `#rrggbb`).
- **Interakce** (varianta 4b): `ui.link` se vkládá do textu, tabulky, seznamu a karet; klik otevře
  poznámku (cesta i název). `ui.button(popisek, obsluha)` — obsluha je funkce (s `open()`,
  `setState()`, `run()`) nebo objekt `{ open }`, `{ command }`, `{ set }`; klik spustí blok znovu
  s `event` a obsluhu zavolá po vykreslení, akce provede aplikace. `ui.input(klíč)` vrací hodnotu
  ze `state`; klik otevře dialog a uložená hodnota blok přepočítá. Stav bloku (`state`) drží
  aplikace podle poznámky a zdroje bloku, jen po dobu běhu.

## Důsledky

- Prvky nejsou přístupné klávesnicí (klik myší; pole přes dialog).
- Změna zdroje bloku zahodí jeho stav.
- Grafy nereagují na barvy tématu.
