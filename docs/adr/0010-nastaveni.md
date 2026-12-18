# 0010: Nastavení: `config.toml` + generovaný panel

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Nastavení musí jít měnit pohodlně v aplikaci i ručně v textovém souboru (verzování, kopírování
mezi počítači). Každý modul přidává vlastní volby (viz [0009](0009-vestavene-moduly.md)).

## Zvažované varianty

1. Jen textový soubor
2. Jen UI, nastavení v interním formátu
3. `config.toml` jako zdroj pravdy + okno Nastavení generované ze schématu

## Rozhodnutí

Varianta 3.

- Každá volba má ve schématu typ, výchozí hodnotu, popis a sekci. Jádro i moduly schéma registrují.
- Okno **Nastavení** (Ctrl+,) se generuje ze schématu: sekce Obecné, Editor, Vzhled, Zkratky,
  Moduly, Šablony, Soubory a sekce zapnutých modulů. Má hledání a změny se projeví hned.
- Zápis z UI zachovává komentáře a pořadí v `config.toml` (`toml_edit`).
- Ruční úprava souboru se projeví živě (watcher). Neplatná hodnota = varování a výchozí hodnota.
- Editor zkratek s detekcí kolizí.
- Dvě úrovně: globální (`~/.config/samar/config.toml`) a vault (`vault/.samar/config.toml`),
  vault má přednost.

## Důsledky

- Nastavení je verzovatelné a přenositelné.
- Nová volba = jeden záznam ve schématu, UI vznikne samo.
- Je potřeba udržovat migrace konfigurace při změně schématu.

## Doplněk 2026-12-17

Okno Nastavení má dnes navíc sekce **Seznamy** (volby s polem tabulek jako TOML) a **O aplikaci**
(verze, licence, cesty ke konfiguraci); viz `SECTIONS` v `samar-app/src/app/settings.rs`. Sekce
modulu se ukáže jen u zapnutého modulu s volbami. Vzhled se zapisuje do `theme.toml`, ne do
`config.toml`.
