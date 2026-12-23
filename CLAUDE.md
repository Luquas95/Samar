# Samar

Nativní Markdown poznámkový nástroj v Rustu (Iced), alternativa k Obsidianu bez pluginů.
Primárně Linux. Android: nová aplikace v Kotlinu (Jetpack Compose) v `android/` nad jádrem v Rustu (`crates/samar-ffi`, ADR 0051) se už sestavuje, na zařízení zatím neověřená; dosavadní zkušební verze v Icedu (`packaging/android/`) dostává jen opravy. Komunikace, dokumentace, commity i issues jsou **česky**.

## Kde co najít

- **Interní dokumentace není v tomto repozitáři.** Architektura, ADR (proč se co rozhodlo), roadmapa, design, glosář, výkon, stav práce (předávka), plán Androidu a kontrakt FFI jsou v interním repozitáři dokumentace, ve složce `Samar`, anglicky. Než navrhneš změnu technologie nebo formátu, přečti tam příslušné ADR; na začátku práce si přečti stav práce a po dokončení kroku ho tam aktualizuj. Do tohoto repozitáře interní dokumenty nepřidávej.
- `docs/FEATURES.md`: které funkce nahrazují které pluginy Obsidianu
- `docs/USER_GUIDE.md`: uživatelská příručka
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
- Každá funkce mimo jádro je **vypínatelný modul** (registr v `samar-app/src/app/modules.rs`) a jeho volby mají sekci v Nastavení (ADR 0009, 0024). Vypnutý modul se nevykresluje a nespouští: hlídá to `module_on` v místě, kde se funkce ukazuje. Co je jádro, říká doplněk ADR 0009.
- Nastavení = schéma voleb + `config.toml`. Nová volba vzniká záznamem ve schématu, UI se generuje (ADR 0010).
- Žádný `unsafe`, žádný `unwrap()` ani `expect()` mimo testy. Hlídají to workspace lints:
  `unsafe_code = "deny"` se dvěma povolenými výjimkami: `android_main` v `samar-app/src/lib.rs`
  (nastavení proměnných prostředí na Androidu) a exporty JNI v `crates/samar-ffi/src/exports.rs`
  (`#[unsafe(no_mangle)]` s `#[allow(unsafe_code)]` u každé funkce, bez bloků `unsafe`); `clippy::unwrap_used` a `clippy::expect_used`
  = `"warn"` (v CI chyba díky `-D warnings`, v testech povolené přes `clippy.toml`; integrační
  testy, benchmarky a ukázky je povolují atributem `#![allow]`). Zámky se zotavují z otrávení
  (`unwrap_or_else(PoisonError::into_inner)`), regulární výrazy v mermaidu jdou přes `Pattern`.
  Kopie ve `vendor/` pravidla workspace nemají.
- Zásadní rozhodnutí (technologie, datový formát, veřejné API, licence) = nové ADR v interní dokumentaci (ne v tomto repozitáři).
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

## Interní dokumentace

Interní dokumentace projektu (specifikace, návrhy, plány, rozhodnutí, revize,
pracovní poznámky) se v tomto repozitáři nevede. Je v repozitáři interní dokumentace
na Forgejo, ve složce `Samar/`. Hledej ji tam a nové interní dokumenty zakládej
tam, ne sem. V tomto repozitáři je jen veřejná dokumentace (README, CHANGELOG
a referenční dokumentace pro uživatele a přispěvatele).
