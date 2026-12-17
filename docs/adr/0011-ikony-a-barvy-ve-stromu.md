# 0011: Ikony a barvy ve stromu souborů v `.samar/tree.toml`

- **Stav:** Přijato
- **Datum:** 2026-10-24

## Kontext

Issue 1.3 žádá ikony (náhrada Iconize) a barvy (File Color) souborů a složek ve stromu. Styl
je vlastnost položky ve vaultu, ne aplikace: má se přenášet s vaultem (synchronizace, git)
a přežít přejmenování a přesun. Systém nastavení ze schématu (ADR 0010) ani registr modulů
(ADR 0009) zatím v kódu nejsou.

## Zvažované varianty

1. Do frontmatteru poznámky (`icon:`, `color:`): nefunguje u složek a mění obsah poznámek.
2. Do `config.toml` jako běžná volba: smíchá konfiguraci s daty, soubor poroste s vaultem.
3. Samostatný soubor `vault/.samar/tree.toml` s mapou cesta → ikona a cesta → barva.

## Rozhodnutí

Varianta 3.

```toml
[icons]
"Projekty" = "★"

[colors]
"Projekty/Samar.md" = "#00aa00"
```

- Klíče jsou cesty relativní k vaultu s `/`. Barva je `#rrggbb`, ikona jeden znak (nebo krátký text).
- Přejmenování a přesun přenese styl s položkou (i uvnitř složky), přesun do koše ho smaže.
- Neplatné hodnoty a rozbitý soubor se ignorují (je to jen vzhled), zápis je atomický.
- Při ručním přejmenování mimo Samar styl ztratí vazbu na položku; to je přijatá cena za jednoduchost.

## Důsledky

- Styl jde verzovat a ručně upravit; stačí na něj jeden soubor a žádná závislost.
- Až vznikne systém nastavení a moduly, ikony a barvy se přesunou do vypínatelného modulu
  se sekcí v Nastavení; formát souboru zůstane.
- Barvy ve stromu jsou pevné hodnoty, nereagují na změnu motivu.

## Doplněk 2026-12-17

Ikony a barvy ve stromu se do vypínatelného modulu nepřesunuly. Podle doplňku
[ADR 0009](0009-vestavene-moduly.md) (2026-12-16) patří strom včetně ikon a barev do jádra;
bez nastavených ikon a barev se nic navíc nekreslí. Formát `.samar/tree.toml` zůstal. Úprava je
v kontextovém menu stromu („Ikona a barva…“).
