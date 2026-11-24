# 0035: Bloky `columns`, `timeline`, `statblock` a `map`; dlaždice OSM jen se svolením a přes `ureq`

- **Stav:** Přijato
- **Datum:** 2026-11-24

## Kontext

Issue 6.3 chce nahradit pluginy Multi-Column Markdown, Timeline/Chronos, Fantasy Statblocks,
Map View a Leaflet. Aplikace je lokální nástroj a dosud nikdy nesáhla na síť. Mapy z OpenStreetMap
ale potřebují dlaždice z `tile.openstreetmap.org`.

## Zvažované varianty

1. **Výpočet bloků:** skript (QuickJS), nebo **rovnou rozbor na uzly v Rustu**. Pro `columns`,
   `timeline` a `statblock` jde o prostý text bez přístupu k vaultu. `map` potřebuje poznámky
   (souřadnice z frontmatteru), takže jede jako deklarativní blok přes `__map` (ADR 0031).
2. **Síť:** vlastní klient přes `std::net` (bez TLS nejde, OSM je jen HTTPS), `curl` jako proces,
   nebo **`ureq` 3 s rustls** (MIT/Apache-2.0, bez async běhu).
3. **Výchozí stav sítě:** zapnuto, nebo **vypnuto** s výslovnou volbou.

## Rozhodnutí

- **`columns`, `timeline`, `statblock`** rozebírá `samar_script::static_nodes` na uzly
  (`Node::Columns`, `Node::Timeline`, `Header`/`Text`/`Table`). Sloupce odděluje řádek `---`
  (nejvýš 6), osa má řádky `- [datum] událost` (řazené podle data), statblock je YAML
  (`name`, `ac`, `hp`, `stats`, `traits`, `actions`…). Zdroj je omezen na 100 kB.
- **`map`** (`samar_script::compile("map", …)` → `__map` → `Node::Map`): `marker: šířka, délka |
  popisek | [[poznámka]]`, `center`, `zoom`, `height`, `folder`/`tag`/`property` (značky z poznámek
  s `location`) a `image:` pro vlastní podklad (souřadnice jsou pak pixely). Projekce a výběr
  dlaždic jsou v `samar_render::map` (čistá logika, bez UI).
- **Síť** (`ureq`, rustls): dlaždice se stahují jen při zapnuté volbě `map.network`
  (**výchozí vypnuto**, platí jen v globálním nastavení uživatele; `config.toml` vaultu se ignoruje, protože vault může být cizí nebo synchronizovaný, stejně jako u oprávnění rozšíření v ADR 0032), s identifikací aplikace v `User-Agent`, nejvýš 4 souběžně, nejvýš 64
  dlaždic na pohled, limit 512 kB a kontrola PNG podpisu. Cache je ve složce uživatele
  (`$XDG_CACHE_HOME/samar/tiles`), ne ve vaultu. Bez svolení se kreslí jen dlaždice z cache
  a mapa to řekne. Pod mapou je uvedený zdroj „© OpenStreetMap“ (požadavek licence).
- Vlastní moduly `columns`, `timeline`, `statblock` a `map` (ADR 0009); `map` závisí na `scripts`.

## Důsledky

- Nová závislost `ureq` (+ `rustls`, `ring`, `webpki-roots`): delší překlad.
- Dokud uživatel síť nepovolí, mapy z dlaždic zůstanou šedé; mapy s vlastním obrázkem fungují vždy.
- Sloupce umí jen nadpisy, odrážky, číslované seznamy, odkazy `[[…]]` a odstavce (bez tučného
  písma a dalších vložených značek).
- Mapa není interaktivní (bez posunu a přiblížení kolečkem); pohled určují `center`, `zoom`
  a značky. Interaktivita zůstává na další práci.
