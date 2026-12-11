# Samar

Nativní Markdown poznámkový nástroj v Rustu (Iced), alternativa k Obsidianu bez pluginů.
Primárně Linux, později Android. Komunikace, dokumentace, commity i issues jsou **česky**.

## Kde co najít

- `docs/ARCHITECTURE.md`: aktuální architektura, crates, moduly, nastavení
- `docs/adr/`: proč se co rozhodlo (ADR 0001–…). Než navrhneš změnu technologie nebo formátu, přečti příslušné ADR.
- `docs/ROADMAP.md`: fáze a úkoly. Stav práce je na GitHubu (issues + milníky), ne v tomto souboru.
- `docs/FEATURES.md`: které funkce nahrazují které pluginy Obsidianu
- `docs/DESIGN.md`: AMOLED téma (černá `#000000`, zelená `#00aa00`)
- `docs/GLOSSARY.md`: pojmy. Používej je jednotně v kódu, dokumentaci i issues.
- `docs/STAV.md`: předávka rozpracované práce (co je hotové, co neověřené, další kroky). Na začátku práce si ji přečti, po dokončení kroku ji aktualizuj.
- `fixtures/vault/`: testovací vault se všemi podporovanými syntaxemi

## Příkazy

```sh
cargo run -p samar-app                                   # aplikace (binárka `samar`)
cargo fmt --all                                          # formátování
cargo clippy --workspace --all-targets -- -D warnings    # lint, musí být čistý
cargo test --workspace                                   # testy
```

Před každým commitem musí projít fmt, clippy i testy. Stejné kontroly běží v CI.

## Pravidla architektury

- Na Iced smí záviset **jen** `samar-app`. Ostatní crates jsou čistá logika bez UI.
- Zdrojem pravdy jsou `.md` soubory. SQLite index je jen cache a musí jít smazat a znovu sestavit (ADR 0004).
- Každá funkce mimo jádro je **vypínatelný modul** se sekcí v Nastavení (ADR 0009). Vypnutý modul se neinicializuje.
- Nastavení = schéma voleb + `config.toml`. Nová volba vzniká záznamem ve schématu, UI se generuje (ADR 0010).
- Žádný `unsafe`, žádný `unwrap()` mimo testy (workspace lints).
- Zásadní rozhodnutí (technologie, datový formát, veřejné API, licence) = nové ADR v `docs/adr/`.
- Nová syntaxe = ukázka ve `fixtures/vault/` + test.
- Závislosti: jen licence kompatibilní s MIT OR Apache-2.0. GPL a podobné předem konzultovat.

## Postup práce

1. Práce vychází z GitHub issue (`gh issue view N`), issues jsou v milnících podle fází.
2. Větev `issue-<číslo>-<krátký-popis>` z aktuálního `main`.
3. Commity česky, první řádek v rozkazovacím způsobu („Přidej parser wikilinků“).
4. PR do `main` s `Closes #N`, milníkem a štítky. Slučuje uživatel, ne Claude.
5. Hotové body v checklistu issue odškrtni.
6. Změny vstupu, myši, schránky nebo vzhledu ověř **ve skutečném okně** (sezení Sway/Wayland,
   postup v `CONTRIBUTING.md` → „Ruční test GUI“), ne jen v testech. Bod neodškrtávej, dokud to
   neproběhlo. Výsledky a screenshoty dej do PR.

## Štítky

Typ práce (jednotné napříč repozitáři):

| Štítek | Kdy |
|---|---|
| `ToDo` | nová funkce k implementaci |
| `Plan` | návrh funkce ke konzultaci |
| `Bug` | chyba |
| `Documentation` | dokumentace |
| `Test` | k otestování uživatelem |
| `Question` | otázka, chybí informace |
| `Help wanted` | potřeba víc pozornosti |
| `Ignore` | nepracovat na tom |

Fáze: `fáze-0` až `fáze-11` (odpovídají milníkům), `průběžně` pro úkoly napříč fázemi.
