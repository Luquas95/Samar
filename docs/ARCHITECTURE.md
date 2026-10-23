# Architektura

## Rozhodnutí

| Oblast | Rozhodnutí | Důvod |
|---|---|---|
| Jazyk | Rust | výkon, bezpečnost, jeden jazyk pro jádro i UI |
| UI | Iced (+ cosmic-text pro sazbu textu) | čistý Rust, GPU, plná kontrola nad editorem, cesta na Android |
| Úložiště | `.md` + YAML frontmatter na disku | soubory jsou zdroj pravdy, čitelné jakýmkoli nástrojem |
| Index | SQLite + FTS5 (cache, kdykoli smazatelná) | okamžitý start bez reparsování vaultu |
| Editor | vlastní (rope + inkrementální parser + vlastní layout) | nativní Live Preview neexistuje jako hotová komponenta |
| Skripty v poznámkách | QuickJS (`rquickjs`) | malý (~1 MB), okamžitý start, JS přímo v poznámce |
| Rozšíření | Wasm Component Model (wasmtime; wasmi jako fallback) | sandbox, libovolný jazyk, typové API přes WIT |
| Mermaid | vlastní nativní renderer v Rustu | žádná závislost na prohlížeči |
| Matematika | sazba z projektu typst | nativní náhrada KaTeXu |
| Platformy | 1. Linux, 2. Android | |
| Synchronizace | až na konci (WebDAV/Nextcloud) | |

## Struktura workspace

```
samar/
├─ crates/
│  ├─ samar-core     # vault, souborové operace, watcher (notify), frontmatter, konfigurace
│  ├─ samar-md       # parser: CommonMark + GFM + rozšíření (wikilinky, ==highlight==, callouty,
│  │                 #   footnotes, tagy, úkoly, embedy), AST s pozicemi pro editor
│  ├─ samar-index    # SQLite: soubory, odkazy, backlinky, tagy, úkoly, frontmatter, FTS5 fulltext
│  ├─ samar-query    # dotazovací jazyk nad indexem (úkoly, tabulky, pohledy)
│  ├─ samar-editor   # buffer (ropey), undo/redo, kurzory, IME, Live Preview dekorace
│  ├─ samar-render   # nativní renderery bloků: mermaid, math, tabulky, timeline, statblock…
│  ├─ samar-script   # QuickJS runtime + Wasm host, společné API pro skripty
│  ├─ samar-template # šablony: proměnné, prompty, JS v šabloně
│  ├─ samar-theme    # načítání tématu (TOML), živý reload
│  └─ samar-app      # Iced aplikace: okna, panely, příkazy, zkratky
└─ docs/
```

Pravidlo: **`samar-app` je jediný crate závislý na Iced.** Všechno ostatní je čistá logika,
testovatelná bez UI a přenositelná (Android, případně web přes Wasm).

## Datový model

- **Vault** = složka na disku. Konfigurace aplikace je ve `vault/.samar/`:
  - `config.toml`: zkratky, homepage, výchozí režimy podle složek
  - `theme.toml`: barvy a fonty (viz [DESIGN.md](DESIGN.md))
  - `templates/`: šablony
  - `scripts/`: sdílené JS moduly pro bloky v poznámkách
  - `extensions/`: Wasm komponenty
  - `cache/index.sqlite`: index, smazatelný kdykoli
- **Poznámka** = `.md` soubor s volitelným YAML frontmatterem.
- **Úkol** = řádek `- [ ]` / `- [x]` s volitelnými metadaty v textu
  (datum, opakování, priorita). Syntaxe je kompatibilní s pluginem Tasks (📅 🔁 ⏫ …).

## Index

1. Při startu se načte `index.sqlite` a porovnají se `mtime` a velikost souborů.
2. Přeparsují se jen změněné soubory, a to na pozadí (rayon).
3. Za běhu sleduje změny watcher (`notify`), takže úpravy z jiných programů se projeví hned.
4. Tabulky: `files`, `links (src, dst, kind)`, `tags`, `tasks`, `props (file, key, value)`,
   `fts (obsah)`.

Cíl: **studený start pod 300 ms** u vaultu s ~1000 poznámkami.

## Editor

Editor je jádro Samaru, jinak řečeno hlavní důvod, proč projekt existuje.

- **Buffer:** `ropey` (rope), operace jako transakce, undo/redo strom.
- **Parsing:** inkrementální, přeparsuje se jen změněný blok.
- **Režimy:**
  - *Zdroj*: čistý Markdown se zvýrazněním syntaxe.
  - *Live Preview*: syntaxe se skrývá mimo řádek s kurzorem (`**tučné**` → **tučné**),
    bloky (mermaid, math, tabulky, obrázky, JS bloky) se vykreslí na místě
    a na klik se rozbalí do zdroje.
  - *Čtení*: plně vykreslený dokument.
- **Sazba:** cosmic-text (shaping, bidi, fallback fontů, emoji).
- **IME a klávesnice:** čeština s diakritikou musí fungovat od prvního dne.
- **Chování:** doplňování `[[`, Tab/Enter v tabulkách, pokračování seznamů, tlačítko
  kopírovat u kódu, Ctrl+K vloží blok kódu, barevné zvýraznění Alt+Shift+1–4.

## Skripty a rozšíření

### JS bloky v poznámkách (QuickJS)

````markdown
```samar-js
const pages = vault.pages({ folder: here.folder, tag: "stav/*" });
const done = pages.filter(p => p.tags.includes("stav/hotovo")).length;
ui.progress(done / pages.length, { label: `${done}/${pages.length} hotovo` });
ui.table(["Poznámka", "Stav"], pages.map(p => [ui.link(p), p.tag("stav/")]));
```
````

- Skript **nemá DOM**. Vrací popis UI (`ui.table`, `ui.list`, `ui.progress`, `ui.grid`,
  `ui.chart`, `ui.heatmap`, `ui.input`…), který Samar nativně vykreslí.
- API: `vault` (pages, read, search), `here` (aktuální poznámka), `tasks`, `ui`, `open()`.
- Bez přístupu k síti a k disku mimo vault. Běh je omezený časem i pamětí.

### Wasm rozšíření

- Rozhraní je popsané ve WIT (`samar:api`), stejné API jako pro JS.
- Napsat se dá v čemkoli, co umí Component Model (Rust, Go, AssemblyScript, JS přes componentize-js).
- Hodí se na výkonnější věci: vlastní renderery bloků, importéry, integrace (Jira…).
- Moduly se kompilují dopředu a ukládají do cache, takže start zůstává rychlý.
- Nejde o „pluginy“ ve stylu Obsidianu: nemají přístup k vnitřku aplikace,
  jen k definovanému API.

## Nativní renderery

| Blok | Řešení |
|---|---|
| `mermaid` | vlastní parser + layout (Sugiyama/dagre pro grafy) + kreslení přes Iced canvas. Pořadí podle využití ve vaultu: flowchart → sequence → class → ER → C4 → architecture |
| `$$ math $$` | sazba matematiky z typst |
| kód | syntax highlighting přes tree-sitter nebo syntect |
| tabulky | nativní mřížka, editovatelná |
| obrázky | `image` crate, líné načítání, cache náhledů |
| Excalidraw/Canvas | vlastní plátno (pozdní fáze), čte formát `.excalidraw.md` |

## Výkon: cíle

- Studený start: < 300 ms
- Otevření poznámky: < 16 ms (1 snímek)
- Psaní: latence < 8 ms i u poznámek s 10 000 řádky
- Fulltext: < 50 ms
- Paměť v klidu: < 100 MB
