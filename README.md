<p align="center"><img src="assets/logo/samar.svg" width="128" alt="Logo Samaru: modrá kapka nad barevnými vlnkami"></p>

# Samar

Nativní Markdown poznámkový nástroj pro Linux a Android (Android ve zkušebním stavu), napsaný v Rustu.
Alternativa k Obsidianu, Joplinu, Notesnooku, Notionu nebo Evernote, která **nemá pluginy**:
všechno potřebné je vestavěné, rychlé a laděné do jednoho vzhledu.

- **Nativní:** Rust + [Iced](https://iced.rs), žádný Electron ani WebView. Android dostane
  vlastní rozhraní v Kotlinu nad stejným jádrem v Rustu ([ADR 0051](docs/adr/0051-android-kotlin-nad-jadrem-v-rustu.md),
  rozpracováno); do té doby běží zkušební verze v Icedu s omezeními (vault jen v úložišti aplikace,
  bez exportu a importu)
- **Data jsou čisté soubory:** `.md` + YAML frontmatter na disku, žádná databáze jako zdroj pravdy
- **AMOLED:** černé pozadí `#000000`, zelený text `#00aa00`
- **Skriptovatelné:** JS bloky přímo v poznámkách (QuickJS), větší rozšíření jako Wasm komponenty
- **Modulární:** 48 vestavěných modulů jde v Nastavení vypnout; vypnutý modul se nevykresluje
  a nespouští (jádro jako strom, záložky nebo koš vypnout nejde)

Dokumentace:

- [Uživatelská příručka](docs/USER_GUIDE.md)
- [Architektura](docs/ARCHITECTURE.md)
- [Výkon a benchmarky](docs/PERFORMANCE.md)
- [Rozhodnutí (ADR)](docs/adr/README.md)
- [Glosář pojmů](docs/GLOSSARY.md)
- [Funkce (náhrada pluginů)](docs/FEATURES.md)
- [Roadmapa](docs/ROADMAP.md)
- [Vzhled (AMOLED téma)](docs/DESIGN.md)
- [Jak přispívat](CONTRIBUTING.md)

## Build

```sh
cargo run -p samar-app
```

## Licence

Dostupné pod licencí [MIT](LICENSE-MIT) nebo [Apache-2.0](LICENSE-APACHE), podle tvé volby.
