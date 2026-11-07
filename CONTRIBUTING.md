# Jak přispívat

## Předpoklady

- Rust stable (verze podle `rust-toolchain.toml`, minimální podle `rust-version` v `Cargo.toml`)
- `rustfmt` a `clippy`

## Build a kontroly

```sh
cargo build                                              # celý workspace
cargo run -p samar-app                                   # spustí aplikaci (binárka `samar`)
SAMAR_THEME=cesta/k/theme.toml cargo run -p samar-app    # s vlastním tématem (jinak ~/.config/samar/theme.toml)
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
4. Pull request do `main` s `Closes #<číslo>` v popisu, s milníkem a štítky.

Pojmy používej podle [glosáře](docs/GLOSSARY.md).

## Štítky

Typ práce (jednotná sada pro všechny repozitáře autora):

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

Fáze: `fáze-0` až `fáze-11` odpovídají milníkům, `průběžně` označuje úkoly napříč fázemi.

## Testovací vault

`fixtures/vault/` obsahuje ukázky všech syntaxí, které Samar podporuje. Při přidání nové
syntaxe přidej i ukázku do fixtures a test, který ji ověřuje. Složka `.samar` testovacího vaultu
je v `.gitignore`, protože ji aplikace sama zapisuje; ukázková konfigurace s pravidly režimů je proto
v `fixtures/current-view-config.toml` (pro ruční test ji zkopíruj do `vault/.samar/config.toml`).

## Ruční test GUI (Wayland / Sway)

Změny vstupu (klávesnice, myš, schránka) se musí ověřit ve skutečném okně, testy `Action` nestačí.
Na Swayi to jde automatizovat:

```sh
S=$(mktemp -d); cp -r fixtures/vault $S/vault
XDG_CONFIG_HOME=$S/config cargo run --release -p samar-app -- $S/vault/README.md &   # oddělená konfigurace
```

| Co | Nástroj |
|---|---|
| psaní přes skutečné rozložení (včetně `cz` a mrtvých kláves) | `ydotool key <kód>:1 <kód>:0` + `swaymsg 'input type:keyboard xkb_switch_layout 1'` |
| psaní libovolného textu | `wtype "text"` |
| pozice ukazatele, klik | `swaymsg 'seat seat0 cursor set X Y'`, `… cursor press/release button1` |
| tažení myší | stisk přes `swaymsg`, pohyb přes `ydotool mousemove -x 5 -y 0` |
| schránka | `wl-copy`, `wl-paste` |
| screenshot okna | `grim -g "X,Y ŠxV"` (geometrie z `swaymsg -t get_tree`) |
| události, které aplikace opravdu dostala | `WAYLAND_DEBUG=1` |

Pasti:

- `seat … cursor set` bere souřadnice **relativně k výstupu**, ne ke globálnímu rozložení
  z `get_tree`. Od y okna odečti y výstupu (`swaymsg -t get_outputs`).
- Během drženého tlačítka `cursor set` neposílá `motion`, proto pohyb při tažení přes `ydotool`.
- `ydotool` potřebuje běžící `ydotoold` a člena skupiny `input`.
- Obsah editoru je nejspolehlivější ověřit přes Ctrl+A, Ctrl+C a `wl-paste`, nebo v souboru po autosave.

## Licence

Samar je dostupný pod licencí MIT nebo Apache-2.0, podle volby uživatele.
Příspěvky jsou přijímány pod stejnými podmínkami.
