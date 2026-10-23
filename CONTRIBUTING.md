# Jak přispívat

## Předpoklady

- Rust stable (verze podle `rust-toolchain.toml`, minimální podle `rust-version` v `Cargo.toml`)
- `rustfmt` a `clippy`

## Build a kontroly

```sh
cargo build                                              # celý workspace
cargo run -p samar-app                                   # spustí aplikaci (binárka `samar`)
cargo fmt --all                                          # formátování
cargo clippy --workspace --all-targets -- -D warnings    # lint
cargo test --workspace                                   # testy
```

Stejné kontroly běží v CI (`.github/workflows/ci.yml`) na každý push do `main` a na každý pull request.
PR se slučuje jen se zelenou CI.

## Struktura

Popis crates a jejich odpovědností je v [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Základní pravidla:

- Na Iced smí záviset jen `samar-app`, ostatní crates jsou čistá logika.
- Každá funkce mimo jádro je vypínatelný modul se sekcí v Nastavení ([ADR 0009](docs/adr/0009-vestavene-moduly.md)).
- Zásadní rozhodnutí (technologie, datový formát, veřejné API) potřebuje ADR v `docs/adr/`
  ([jak na to](docs/adr/README.md)).

## Postup práce

1. Práce se plánuje v [issues](https://github.com/Luquas95/Samar/issues) podle
   [milníků](https://github.com/Luquas95/Samar/milestones) (fáze z [docs/ROADMAP.md](docs/ROADMAP.md)).
2. Pro každé issue vlastní větev: `issue-<číslo>-<krátký-popis>`, např. `issue-1-workspace`.
3. Commity v češtině, první řádek stručně v rozkazovacím způsobu („Přidej parser wikilinků“).
4. Pull request do `main` s `Closes #<číslo>` v popisu.

## Testovací vault

`fixtures/vault/` obsahuje ukázky všech syntaxí, které Samar podporuje. Při přidání nové
syntaxe přidej i ukázku do fixtures a test, který ji ověřuje.

## Licence

Samar je dostupný pod licencí MIT nebo Apache-2.0, podle volby uživatele.
Příspěvky jsou přijímány pod stejnými podmínkami.
