# Architektura

## Rozhodnutí

| Oblast | Rozhodnutí | Důvod |
|---|---|---|
| Jazyk | Rust | výkon, bezpečnost, jeden jazyk pro jádro i UI |
| UI | Iced (+ cosmic-text pro sazbu textu) | čistý Rust, GPU, plná kontrola nad editorem, cesta na Android |
| Úložiště | `.md` + YAML frontmatter na disku | soubory jsou zdroj pravdy, čitelné jakýmkoli nástrojem |
| Index | SQLite + FTS5 (cache, kdykoli smazatelná) | okamžitý start bez reparsování vaultu |
| Editor | vlastní (rope + inkrementální zvýraznění po řádcích + vlastní layout) | nativní Live Preview neexistuje jako hotová komponenta |
| Skripty v poznámkách | QuickJS (`rquickjs`) | malý (~1 MB), okamžitý start, JS přímo v poznámce |
| Rozšíření | Wasm Component Model (wasmtime; bez záložního interpretu) | sandbox, libovolný jazyk, typové API přes WIT |
| Mermaid | vlastní nativní renderer v Rustu | žádná závislost na prohlížeči |
| Matematika | sazba z projektu typst | nativní náhrada KaTeXu |
| Funkce | vestavěné, vypínatelné moduly | rychlost závisí jen na zapnutých funkcích |
| Nastavení | `config.toml` + okno Nastavení generované ze schématu | verzovatelné i pohodlné |
| Platformy | 1. Linux, 2. Android | |
| Synchronizace | WebDAV (Nextcloud), [ADR 0040](adr/0040-synchronizace-webdav.md) | |

Zdůvodnění jednotlivých rozhodnutí je v [ADR](adr/README.md).

## Struktura workspace

```
samar/
├─ crates/
│  ├─ samar-core     # vault, souborové operace, watcher (notify), frontmatter,
│  │                 #   konfigurace a její schéma, registr modulů
│  ├─ samar-md       # parser: CommonMark + GFM + rozšíření (wikilinky, ==highlight==, callouty,
│  │                 #   footnotes, tagy, úkoly, embedy), AST s pozicemi pro editor
│  ├─ samar-index    # SQLite: soubory, odkazy, backlinky, tagy, úkoly, frontmatter, FTS5 fulltext
│  ├─ samar-query    # dotazovací jazyk nad indexem (úkoly, tabulky, pohledy)
│  ├─ samar-editor   # buffer (ropey), undo/redo, kurzory, IME, Live Preview dekorace
│  ├─ samar-graph    # graf odkazů: model, filtry, silové rozložení, radar (bez UI)
│  ├─ samar-sync     # synchronizace přes WebDAV: plán, 3-way merge, šifrování, klient HTTP (bez UI)
│  ├─ samar-integrations # AI agent jako podproces, Jira, import médií z veřejných API (bez UI)
│  ├─ samar-canvas   # plátno (JSON Canvas), Excalidraw a draw.io jako scéna s úpravami (bez UI)
│  ├─ samar-reader   # čtečka PDF (hayro) a EPUB, anotace v Markdownu (bez UI)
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
  - `config.toml`: výchozí režim editoru (`[editor] mode = "live-preview"`, `"source"` nebo `"reading"`) a pravidla `[[editor.rule]]`,
    zkratky (`[keys]`, např. `quick-switcher = "Alt+O"`, prázdný text akci odpojí;
    akce: `quick-switcher`, `command-palette`, `search`, `home`, `close-tab`, `next-tab`,
    `previous-tab`, `history-back`, `history-forward`, `focus-other-group` (F6), `split-right`, `split-down`,
    `close-group`, `settings` (Ctrl+,), `tasks-view` (Ctrl+Shift+U), `time-view`, `task-track`, `template-insert`, `daily-note`, `weekly-note`, `monthly-note`, `save` (Ctrl+S), `lint-note`, `history-restore`, `note-merge`, `note-extract`, `meta-edit`, `import-data`, `task-edit` (Ctrl+Shift+T), `task-toggle` (Ctrl+L), `task-postpone-day`,
    `task-postpone-week`, `task-priority-up`, `task-priority-down`, `toggle-mode` (Ctrl+E), `find` (Ctrl+F), `replace` (Ctrl+H), `find-next` (F3), `find-previous` (Shift+F3), `toggle-reading` (Ctrl+Shift+E); `split-right`, `split-down` a
    `close-group` jsou bez výchozí zkratky, dostupné v paletě příkazů), `homepage`
  - `theme.toml`: barvy a fonty (viz [DESIGN.md](DESIGN.md))
  - `templates/`: šablony (složku mění `[templates] folder`, viz [Šablony](#šablony))
  - `scripts/`: sdílené JS moduly pro bloky v poznámkách
  - `extensions/`: Wasm komponenty
  - `timelog.toml`: změřený čas u úkolů (viz [ADR 0023](adr/0023-pomodoro-a-mereni-casu.md))
  - `types.toml`: typy vlastností frontmatteru pro celý vault (viz [ADR 0019](adr/0019-vlastnosti-tagy-a-poznamky-slozek.md))
  - `tree.toml`: ikony a barvy souborů a složek ve stromu (viz [ADR 0011](adr/0011-ikony-a-barvy-ve-stromu.md))
  - `bookmarks.toml`: záložky (seznam cest poznámek), vzniká při první záložce
  - `history/`: verze poznámek (`history/<cesta poznámky>/<čas>.md`), smazatelné kdykoli
  - `rescue/`: záchranné kopie neuloženého textu (`rescue/<cesta poznámky>`), po obnově zmizí
- **Cache vaultu** leží mimo vault, aby ji Syncthing, Nextcloud ani jiná synchronizace složky
  nenosila mezi zařízeními ([ADR 0050](adr/0050-kompatibilita-s-obsidianem-a-cache-mimo-vault.md)):
  `$XDG_CACHE_HOME/samar/vaults/<název>-<otisk cesty>/` (jinak `~/.cache/samar/…`).
  - `index.sqlite`: index, smazatelný kdykoli
  - `recent.toml`: nedávno otevřené poznámky, smazatelné kdykoli
  - Stará `.samar/cache/` ve vaultu se při otevření vyprázdní (nedávné poznámky se převezmou).
    Knihovny bez aplikace (`Vault::open`) i testy drží cache dál ve `.samar/cache/`.
- **Co ve `.samar/` synchronizovat:** konfiguraci, šablony, skripty, záložky a `timelog.toml`
  ano. `history/` a `rescue/` jsou místní zálohy a ze synchronizace jdou vynechat: v Syncthingu
  řádky `.samar/history` a `.samar/rescue` v `.stignore`, v klientu Nextcloudu stejné vzory
  v „Ignorované soubory“. Vestavěná synchronizace Samaru `.samar/` vynechává celou.
- **Vault z Obsidianu:** `.obsidian/app.json` se jen čte, nikdy nezapisuje
  (`samar_core::obsidian`): složka příloh (`attachmentFolderPath`), umístění nových poznámek
  (`newFileLocation`, `newFileFolderPath`) a tvar nových odkazů (`useMarkdownLinks`,
  `newLinkFormat`). Vlastní volby `[attachments]` a `[new-notes]` mají přednost.
  Relativní odkazy (`[x](../složka/x.md)`, `[[../x]]`) se berou od složky poznámky a při přesunu
  zůstanou relativní. Bloky `dataview` (DQL jako `query`) a `dataviewjs` (vrstva `dv.*` nad
  `samar-js`) se vykreslí bez přepsání souboru (ADR 0052); příkazy Templateru `<% … %>` Samar
  nevykonává a ukáže je jako kód.
- **Nedávné vaulty** jsou stav UI mimo vault: `~/.local/state/samar/recent-vaults.toml`
  (`$XDG_STATE_HOME`), nejvýše 10 položek.
- **Zápis souborů** je atomický (dočasný soubor ve stejné složce + `rename`). Samar nikdy nepřepíše
  soubor, který se na disku změnil od posledního načtení nebo uložení; nabídne načtení z disku
  nebo přepsání. Přepsání nejdřív uloží verzi z disku do historie verzí.
- **Záchranné kopie** (`.samar/rescue/<cesta>`, `samar_core::rescue`, ADR 0049) drží neuložený
  text při konfliktu, při zavření okna bez uložení, při SIGTERM/SIGINT/SIGHUP (`signal-hook`)
  a při pádu (panic hook). Po otevření vaultu je aplikace nabídne k obnově, po uložení se smažou.
- **Poznámka** = `.md` soubor s volitelným YAML frontmatterem.
- **Úkol** = řádek `- [ ]` / `- [x]` s volitelnými metadaty v textu
  (datum, opakování, priorita). Syntaxe je kompatibilní s pluginem Tasks (📅 🔁 ⏫ …).

## Moduly

Viz [ADR 0009](adr/0009-vestavene-moduly.md). Jádro (vault, index, editor, navigace, nastavení)
je vždy zapnuté. Všechno ostatní je modul.

```rust
pub trait Module {
    fn manifest(&self) -> &Manifest;              // id, název, popis, závislosti, výchozí stav
    fn register(&self, ctx: &mut ModuleCtx);      // příkazy, zkratky, panely, bloky, události
    fn init(&mut self) {}                         // volá se jen u zapnutého modulu
    fn shutdown(&mut self) {}
}
```

V `ModuleCtx` modul registruje příkazy, zkratky, panely, typy bloků (renderery),
pohledy a reakce na události (otevření a uložení souboru, změna indexu).

```toml
# config.toml
[modules]
tasks = true
kanban = true
mermaid = true
excalidraw = false   # vypnuto: neinicializuje se, bloky se zobrazí jako kód
statblocks = false
```

- Zapnutí a vypnutí za běhu bez restartu. Závislosti se kontrolují: vypnutí modulu,
  na kterém závisí jiný zapnutý, si vyžádá potvrzení.
- **Implementace** ([ADR 0024](adr/0024-registr-modulu.md)): `samar_core::{Module, Registry}`,
  vestavěné moduly v `samar-app/src/app/modules.rs`: `word-count` (vzor), `tasks`,
  `task-views`, `time`, `kanban`, `toc`, `outline`, `properties`, `tags`, `tables`,
  `highlightr`, `toolbar`, `edit-toolbar`, `selection-toolbar`, `note-toolbar`, `emoji`, `link-preview`, `folder-notes`,
  `templates`, `daily-notes`, `calendar`, `linter`, `history`, `meta-edit`, `note-composer`,
  `importer`, `scripts`, `declarative`, `extensions`, `math`, `mermaid`, `columns`, `timeline`,
  `statblock`, `map`, `graph`, `zoom`, `folding`, `spellcheck`, `export`.
  Modul registruje (`register`) příkazy, panely, bloky a události; registr skryje příkazy
  a zkratky vypnutých modulů, jejich záložky panelu, a jejich bloky vykreslí jako kód. Za běhu
  se přepíná v paletě („Modul: zapnout/vypnout …“), změna se zapíše do `[modules]`.
- Cargo features (`--no-default-features --features tasks,mermaid`) umožní moduly vynechat při kompilaci.
- Moduly komunikují jen přes `ModuleCtx` a události, nikdy přímým voláním jiného modulu.

## Nastavení

Viz [ADR 0010](adr/0010-nastaveni.md).

- **Zdroj pravdy:** `~/.config/samar/config.toml` (globální) a `vault/.samar/config.toml`
  (pro vault, má přednost).
- **Schéma:** každá volba má klíč, typ, výchozí hodnotu, popis a sekci. Schéma registruje
  jádro i každý modul.
- **Okno Nastavení** (Ctrl+,): generované ze schématu, s hledáním a okamžitým projevem změn.
  - Sekce: Obecné, Editor, Vzhled, Zkratky, Moduly, Šablony, Soubory, Seznamy, O aplikaci
    a sekce zapnutých modulů. Hledání najde volby i moduly.
  - Vzhled (`theme.preset`, `theme.font.*`, `theme.colors.*`) se zapisuje do `theme.toml`
    vaultu, ne do `config.toml`; předvolby `samar_theme::PRESETS` (`amoled`, `light`).
  - Seznamy: volby s polem tabulek (`toolbar.item`, `editor.rule`, `templates.rule`,
    `tasks.status`, `extensions`) se upravují jako TOML (`settings::read_block`/`write_block`).
  - O aplikaci: verze, licence, cesty ke konfiguraci a odkaz na příručku (F1 = přehled zkratek).
  - V sekci Moduly je seznam modulů s přepínačem, popisem a závislostmi.
  - V sekci Zkratky je editor s detekcí kolizí.
- **Zápis:** `toml_edit`, zachová komentáře a pořadí. Ruční úprava souboru se projeví
  živě, neplatná hodnota = varování + výchozí hodnota.
- **Implementace** ([ADR 0025](adr/0025-schema-nastaveni-vrstvy-a-migrace.md)):
  `samar_core::settings` (schéma `Setting`, vrstvy `Layers`, `write_value`, `validate`,
  `migrate`), okno `app/settings.rs`. Volby jádra: `homepage`, `editor.mode`, `editor.indent`,
  `editor.line-width`, `editor.wrap`, `editor.autosave-delay`,
  `formatting.colored-tags`, `formatting.default-highlight`, `new-notes.location`, `new-notes.link-format`,
  `new-notes.folder`; volby modulů registruje modul
  (`ModuleCtx::setting`): `tasks.*`, `pomodoro.*`, `links.preview-delay`, `folder-notes.*`,
  `templates.*`, `daily-notes.*`, `weekly-notes.*`, `monthly-notes.*`, `linter.*`, `history.*`.
  Okno má přepínač „Ukládat do: vaultu / globálního nastavení“, u každé volby původ hodnoty
  a „Výchozí“. Soubory sleduje `samar_core::watch_files`. Migrace převádí dřívější volby
  funkcí, které se staly moduly, do `[modules]`.

## Šablony

Viz [ADR 0026](adr/0026-sablony-dvoufazove-vyplneni-a-quickjs.md). Šablona je Markdown ve složce
šablon se značkami `{{title}}`, `{{folder}}`, `{{date}}`, `{{date:FORMAT}}` (tokeny moment.js),
`{{time}}`, `{{cursor}}`, `{{prompt:Otázka}}`, `{{select:a|b|c}}` a `{{js: kód}}`.

- `samar-template`: `questions` (otázky šablony) a `render` (vyplnění s odpověďmi, pozice kurzoru,
  chyby skriptů), `format_date`.
- `samar-script`: `eval_to_string` vyhodnotí skript v QuickJS (bez disku a sítě, limit času
  a paměti).
- Aplikace (`app/templates.rs`, modul `templates`): nová poznámka dostane šablonu podle
  `[[templates.rule]]` (jinak `[templates] default`), příkaz `template-insert` vloží šablonu
  na místo kurzoru. Otázky se kladou v dialogu, Escape ho zavře.

```toml
[templates]
folder = ".samar/templates"   # výchozí
default = ""                  # šablona nové poznámky bez pravidla

[[templates.rule]]
folder = "Projekty"           # nebo pattern = "**/*.log.md"
template = "projekt"          # .samar/templates/projekt.md
```

## Denní poznámky

Viz [ADR 0027](adr/0027-denni-tydenni-a-mesicni-poznamky-kalendar.md). Cesta = `folder` + datum
začátku období ve formátu `format` + `.md`; neexistující poznámka se založí a vyplní šablonou
`template` (`app/daily.rs`, modul `daily-notes`). Záložka Kalendář v pravém panelu (modul
`calendar`) ukazuje měsíc s čísly týdnů a označí dny, týdny a měsíc, které poznámku mají.

```toml
[daily-notes]
folder = "Denní"          # výchozí kořen vaultu
format = "YYYY-MM-DD"     # moment.js, smí obsahovat /
template = "denní"        # šablona ze složky šablon

[weekly-notes]            # format výchozí GGGG-[W]WW (pondělí týdne)
[monthly-notes]           # format výchozí YYYY-MM
```

## Údržba

Viz [ADR 0028](adr/0028-udrzba-linter-historie-skladani-vlastnosti-import.md).

- **Linter** (`samar_md::lint`, `app/maintenance.rs`): pravidla `[linter]`, Ctrl+S uloží
  a s `on-save = true` předtím poznámku upraví; automatické ukládání neformátuje.
- **Historie verzí** (`samar_core::history`): `Workspace::save` ukládá verze do
  `.samar/history`, příkaz `history-restore` je obnoví. Při přejmenování a přesunu jde historie
  s poznámkou i složkou (`move_history` v `Workspace::moved_state`). Po otevření vaultu vlákno
  `samar-history` volá `prune`: verze starší než `keep-days` (u existující poznámky kromě poslední,
  u smazané všechny) a nejstarší verze nad `[history] max-mb`.
- **Smazané a historie** (`samar_core::deleted`, `app/deleted.rs`, tab `:smazané`): položky koše
  systému smazané z vaultu (`trash::os_limited`) a `.samar/trash` (Android), historie smazaných
  poznámek (`history::orphans`) a verze poslední poznámky s řádkovým rozdílem (`history::diff`).
  Obnovení na obsazené místo zvolí „Název 1.md“ (u koše systému odmítne).
- **Skládání poznámek** (`app/maintenance.rs`, `samar_index::retarget_links`): sloučení
  a extrakce výběru.
- **Úprava vlastností** (`app/meta_edit.rs`): rychlá a hromadná změna frontmatteru.
- **Import** (`samar_core::import`, `app/importer.rs`): CSV/JSON → poznámky podle šablony
  (`{{field:sloupec}}`).

```toml
[linter]
on-save = false               # upravit při Ctrl+S
trailing-spaces = true
max-blank-lines = 1           # 0 = bez omezení
heading-blank-lines = true
list-marker = ""              # "-", "*" nebo "+"
final-newline = true
modified-property = ""        # např. "upraveno"

[history]
interval = 5                  # minuty mezi verzemi
keep-days = 7
```

## Strom souborů

Levý panel ukazuje složky a poznámky z disku (`Vault::tree`): složky nahoře, řazení A–Z / Z–A /
podle změny, rozbalení drží aplikace. Operace (`Vault::create_note`, `create_folder`, `rename`,
`trash`) leží v `samar-core`, nepřepisují existující cíl a nepustí cestu přes symlink mimo vault.
Přejmenování a přesun nejdřív připraví plán (`samar_index::plan_rename`). Odkazy (wikilinky,
embedy, Markdown odkazy) se v ostatních poznámkách přepíšou jen tam, kde by po přesunu přestaly
mířit na stejný soubor; alias, `#nadpis` a `^blok` zůstávají. Odkaz na jinou poznámku stejného
jména, který by po přesunu tiše změnil cíl, dostane cestu původního cíle. Smazání jde do koše
systému (XDG Trash).

Hromadné operace (přesun s přepisem odkazů, i tažením ve stromu; přejmenování tagu; úprava
vlastností ve víc poznámkách; sloučení) mají společný průběh (ADR 0048, `app/bulk.rs`):

1. plán `BulkPlan` (přesun + `FileChange { path, before, after }`), na disku se nic nemění;
2. náhled `Prompt::ConfirmBulk`: kolik a které poznámky se přepíšou;
3. `samar_index::apply_plan` ověří, že se poznámky od náhledu nezměnily, přesune a zapíše.
   Při chybě uprostřed vrátí už zapsané poznámky i přesun;
4. každá přepsaná poznámka dostane verzi v historii a `Workspace` si operaci zapamatuje pro
   příkaz „Vrátit poslední hromadnou operaci“ (`undo-bulk`, `samar_index::revert_plan`).

Strom ukazuje i přílohy, které Obsidian zobrazuje (obrázky, zvuk, video:
`samar_core::attachments::is_attachment`); klik je otevře v systému. Ostatní soubory (`.txt`,
skryté…) neukazuje. Dotaz na smazání složky je spočítá (`attachments::unlisted_files`) a upozorní,
že se smažou s ní.

## Přílohy

Obrázek ze schránky a soubor přetažený zvenku (#216, [ADR 0044](adr/0044-prilohy-schranka-a-pretazeni.md))
ukládá `samar_core::attachments`. Složka příloh je volba `[attachments] folder` (Nastavení →
Soubory); prázdná převezme `attachmentFolderPath` z `.obsidian/app.json`, jinak `Přílohy`. Tvar je
Obsidianu: `/` kořen, `./` složka poznámky, `./Obrázky` její podsložka, jiný text cesta od kořene
(`..` se odmítne). Soubor nikdy nepřepíše existující (`název 1.png`…).

- **Schránka:** Ctrl+V bez textu ve schránce pošle `Action::PasteImage`; aplikace mimo hlavní
  vlákno přečte obrázek přes `wl-paste` (Wayland) nebo `xclip` (X11) (`system::clipboard_image`,
  do 64 MiB), uloží ho jako `Obrázek RRRRMMDDHHMMSS.png` a vloží `![[…]]` (s formátem odkazů
  Markdown `![](cesta)`). Na Androidu zatím ne.
- **Přetažení:** Wayland backend winitu soubory nepředával; úprava ve `vendor/winit`
  (`platform_impl/linux/wayland/dnd.rs`) přijme `text/uri-list`, během tažení posílá `CursorMoved`
  a po puštění `DroppedFile` pro každý místní soubor. Editor puštění nad sebou zachytí
  (`Action::DropFile`) a vloží odkaz v bodě puštění; soubor, který už ve vaultu je, se nekopíruje.
  Mimo editor se soubor zkopíruje do složky stromu pod ukazatelem, jinak do kořene vaultu.
- **Odchozí odkazy:** index zná jen poznámky; `Index::outgoing` u cíle s jinou příponou než `.md`
  dohledá soubor ve vaultu (`Vault::find_file`) a označí ho `attachment`. Panel ho otevře jako
  dokument, nebo v systému.
- **Obrázky z internetu:** `![](https://…)` se pozná jako obrázek i bez přípony. Stahuje se jen se
  zapnutou globální volbou `images.network` (výchozí vypnuto, jako dlaždice map v ADR 0035):
  na pozadí, nejvýš 4 najednou, do 20 MiB, jen soubor, který knihovna `image` pozná jako obrázek,
  do `$XDG_CACHE_HOME/samar/images/<hash>.<přípona>` (`editor_view/remote.rs`). Po stažení editor
  přepočítá sazbu (`Action::RefreshImages`). Bez volby se ukáže jen to, co už v cache je.
  Stahuje se jen z veřejných adres: hostitel se přeloží a žádná jeho adresa nesmí být
  `localhost`, soukromý rozsah, link-local, CGNAT ani ULA; přesměrování se nenásledují. Cizí vault
  tak přes obrázek nepošle požadavek do místní sítě.

## Index

`samar-md` rozparsuje poznámku (CommonMark + GFM přes `pulldown-cmark`, wikilinky, embedy, tagy,
ID bloků, úkoly s metadaty a frontmatter; všechno s bajtovými pozicemi). `samar-index` z toho
plní SQLite v cache vaultu (`index.sqlite`, viz výše).

1. Při startu se index otevře a porovnají se `mtime` a velikost souborů.
2. Přeparsují se jen změněné soubory, paralelně (rayon), a zapíšou se jednou transakcí.
3. Běží to na vlastním vlákně (`Indexer`), takže UI neblokuje; průběh je ve stavovém řádku.
4. Za běhu watcher (`notify`) posílá změny indexeru, takže úpravy z jiných programů se projeví hned.
   Událost složky (přejmenování, přesun, smazání) spustí úplné porovnání, protože poznámky v ní
   vlastní událost nemají.
5. Index vynechává složky `node_modules`, složku šablon a `[index] exclude`; z poznámky čte nejvýš
   8 MiB (`MAX_NOTE_BYTES`). Příkaz palety „Sestavit index znovu“ index zahodí a sestaví od nuly.
6. Index s jinou verzí schématu nebo poškozený se zahodí a sestaví znovu (je to jen cache).

Tabulky: `files` (cesta, mtime, velikost, název), `links (src, dst, kind, target, heading, block,
alias, pos)`, `tags`, `props (file, key, value)`, `tasks` (stav, termíny, priorita, opakování…)
a `fts` (FTS5, `unicode61 remove_diacritics 2`, takže „kun“ najde „kůň“).

Cíl odkazu (`links.dst`) se rozpoznává po každé změně: přesná cesta bez `.md`, jinak krátký název
(při shodě vyhrává nejkratší cesta), nakonec alias z frontmatteru. Neexistující cíl má `dst = NULL`.
Upravená poznámka si nechává `files.id`; nezměnil-li se seznam poznámek ani její aliasy, vyřeší se
jen odkazy z ní (`resolve::links_from`), jinak všechny. U 5000 poznámek je úprava jedné ~17 ms
místo ~640 ms (ladicí sestavení, `measure_single_update_in_a_large_vault`).

Cíl: **studený start pod 300 ms** u vaultu s ~1000 poznámkami. Měří ho
`cargo bench -p samar-index`: otevření a kontrola nezměněných 1000 poznámek trvá ~3,5 ms,
s 10 změněnými ~60 ms, sestavení od nuly ~410 ms (na pozadí).

## Editor

Editor je jádro Samaru, jinak řečeno hlavní důvod, proč projekt existuje.

- **Buffer:** `ropey` (rope), operace jako transakce, undo/redo strom.
- **Parsing:** zvýraznění je inkrementální po řádcích: přepočítá se od změněného řádku, dokud se stav
  na konci řádku mění (bloky kódu, frontmatter). Úplný rozbor poznámky (`samar_md::parse`: odkazy,
  úkoly, nadpisy) běží nad celým textem, pro index na pozadí a líně pro odkazy pod myší.
- **Režimy:**
  - *Zdroj*: čistý Markdown se zvýrazněním syntaxe.
  - *Live Preview* (výchozí, Ctrl+E přepíná): syntaxe se skrývá mimo řádek s kurzorem
    (`**tučné**` → **tučné**), bloky (obrázky, čára, kód, frontmatter, callouty a později tabulky,
    mermaid, math, JS bloky) se vykreslí na místě a na klik se rozbalí do zdroje.
    Viz [Live Preview](#live-preview) a [ADR 0012](adr/0012-live-preview-atributy-radku.md).
  - *Čtení*: plně vykreslený dokument jen pro čtení (jako Live Preview, ale nic se nerozbaluje do
    zdroje a nejde psát). Viz [Režim poznámky](#režim-poznámky-a-current-view) a
    [ADR 0013](adr/0013-rezim-poznamky-cteni-a-current-view.md).
- **Sazba:** cosmic-text (shaping, bidi, fallback fontů, emoji).
- **Široké tabulky a kód** ([ADR 0053](adr/0053-vodorovny-posun-tabulek-a-kodu.md)): při
  zalamování se řádky tabulek a ohrazených bloků kódu nezalamují (`unwrap_blocks` po každé úpravě
  sazby v `EditorState::with_buffer`, `Styler::scroll_block`). Blok, který se nevejde, je pás
  (`EditorState::scroll_bands`) s vlastním posunem (`Action::ScrollBlock`, kurzor ho táhne za
  sebou). Widget kreslí sazbu po pásech s ořezem a obdélníky v pásu přenese přes
  `EditorState::place`; body z myši posune zpět `content()`. Bez zalamování se posouvá celý editor.
- **IME a klávesnice:** čeština s diakritikou musí fungovat od prvního dne.
- **Chování:** doplňování `[[`, Tab/Enter v tabulkách, pokračování seznamů, tlačítko
  kopírovat u kódu, Ctrl+K vloží blok kódu, barevné zvýraznění Alt+Shift+1–4.
- **Zoom, skládání, pravopis** (#218, [ADR 0045](adr/0045-pravopis-hunspell-skladani-a-zoom.md)):
  - *Zoom* (`app/zoom.rs`): Ctrl+kolečko (`Action::Zoom`), Ctrl+=/Ctrl++, Ctrl+- a Ctrl+0 mění
    `Samar::zoom`, násobek velikosti písma z tématu pro všechny editory.
  - *Skládání* (`Styler::section_range`, `list_range`, `section_folds`): nadpis skryje sekci
    do dalšího nadpisu stejné nebo vyšší úrovně, položka seznamu víc odsazené řádky. Skryté
    řádky mají výšku `COLLAPSED` ve všech režimech. Za sbaleným řádkem je `⋯` (klik rozbalí).
    Kurzor ve skrytém řádku sbalení zruší (`unfold_around`). Ovládání: Alt+F (`fold-toggle`),
    `fold-all`, `unfold-all` a kontextové menu.
  - *Pravopis* (`app/spell.rs`): `hunspell -a` ze systému s jazyky ze `spellcheck.languages`
    a osobním slovníkem `.samar/slovnik.txt`. `masked_lines` nahradí kód, odkazy, tagy, značky
    a bloky mezerami se stejným počtem bajtů. Kontrola běží po otevření poznámky a po uložení.
    `EditorState::misspellings` kreslí `Decor::Squiggle` jen tam, kde slovo na místě pořád je.
    Návrhy a „Přidat do slovníku“ jsou v kontextovém menu.
- **Export a tisk** (#219, [ADR 0046](adr/0046-export-pdf-html-a-tisk.md), `samar-render::export`,
  `app/export.rs`): komentáře se odstraní, callouty označí a `pulldown-cmark` dá události.
  - *HTML* (`to_html_document`, `to_html_fragment`) přes `pulldown_cmark::html`: obrázky jsou
    `data:` URI, mermaid vložené SVG, vzorce PNG. Fragment jde do schránky jako `text/html`
    (`system::copy_html`).
  - *PDF* (`to_pdf`, `to_typst`): události se převedou na zdroj typstu (text jen v literálech
    `#"…"`), obrázky a diagramy jsou virtuální soubory, výstup dá `typst-pdf`.
  - *Tisk*: PDF v novém souboru jen pro uživatele (`XDG_RUNTIME_DIR`) otevře systémový prohlížeč PDF.
  - HTML z poznámky (kromě `<br>`) a odkazy s jiným schématem než http(s)/mailto/tel/ftp jsou v exportu jen text.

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

- **Implementace** ([ADR 0029](adr/0029-bloky-samar-js-quickjs.md)): `samar_script::run_block`
  spustí blok jako ES modul s API `vault` (`pages`, `page`, `read`, `search`), `here`, `tasks`,
  `state`, `open()`, `ui.text()`, `console.log()`; aplikace (`app/scripts.rs`, modul `scripts`)
  počítá bloky otevřené poznámky nad stránkami z indexu (`Index::pages`) a výsledky drží v cache,
  po změně dat je přepočítá. Moduly se importují z `.samar/scripts/`. Chyba je v bloku s řádkem.
- **UI prvky** ([ADR 0030](adr/0030-ui-prvky-skriptu.md)): `ui.text`, `ui.header`, `ui.list`,
  `ui.table`, `ui.card`, `ui.grid`, `ui.link`, `ui.progress`, `ui.heatmap`, `ui.chart`
  (bar/line/pie), `ui.input` a `ui.button` (obsluha s `open()`, `setState()`, `run()`). Editor
  je kreslí dekoracemi (`editor_view/state/script_ui.rs`), grafy přes tiny-skia.
- **Deklarativní bloky** ([ADR 0031](adr/0031-deklarativni-bloky.md)): `query` (Dataview DQL:
  TABLE/LIST/CARDS, FROM a kroky WHERE, SORT, GROUP BY, FLATTEN, LIMIT v pořadí zápisu), `base` (Obsidian Bases: filtry, vzorce, pohledy),
  `progress`, `heatmap`, `button`; `samar_script::compile` je přeloží na JS a běží jako `samar-js`.
- Skript **nemá DOM**. Vrací popis UI (`ui.table`, `ui.list`, `ui.progress`, `ui.grid`,
  `ui.chart`, `ui.heatmap`, `ui.input`…), který Samar nativně vykreslí.
- API: `vault` (pages, read, search), `here` (aktuální poznámka), `tasks`, `ui`, `open()`.
- Bez přístupu k síti a k disku mimo vault. Běh je omezený časem i pamětí.

### Wasm rozšíření

- Rozhraní je popsané ve WIT (`samar:api`), stejné API jako pro JS.
- Napsat se dá v čemkoli, co umí Component Model (Rust, Go, AssemblyScript, JS přes componentize-js).
- Hodí se na výkonnější věci: vlastní renderery bloků, importéry, integrace (Jira…).
- Moduly se kompilují dopředu a ukládají do cache, takže start zůstává rychlý.
- **Implementace** ([ADR 0032](adr/0032-wasm-rozsireni.md)): WIT `crates/samar-script/wit/samar-api.wit`,
  host `samar_script::Extensions` (wasmtime 51, WASI p2 bez souborů, palivo a limity paměti),
  cache v `$XDG_CACHE_HOME/samar/wasm`, rozšíření v `.samar/extensions/*.wasm`; oprávnění
  `[extensions.název] read, write, network, sha256` jen v globálním `config.toml`;
  ukázka `extensions/samar-slova` (blok `slova`).
- Nejde o „pluginy“ ve stylu Obsidianu: nemají přístup k vnitřku aplikace,
  jen k definovanému API.

## Nativní renderery

| Blok | Řešení |
|---|---|
| `columns`, `timeline`, `statblock` | bloky rozebrané rovnou na uzly (`samar_script::static_nodes`), ADR [0035](adr/0035-bloky-sloupce-osa-statblock-a-mapy.md) |
| `graph` | tab Graf: globální a lokální graf odkazů a radar; `samar-graph` + canvas ([ADR 0036](adr/0036-graf-odkazu-a-radar.md)) |
| `map` | mapa poznámek a vlastního obrázku; dlaždice OSM přes `ureq` jen s volbou `map.network` ([ADR 0035](adr/0035-bloky-sloupce-osa-statblock-a-mapy.md)) |
| `mermaid` | vlastní parser + layout (Sugiyama pro grafy) → scéna kreslená přes Iced canvas, export SVG/PNG ([ADR 0034](adr/0034-mermaid-scena-a-iced-canvas.md)). Typy: flowchart, sequence, class, ER, C4, architecture, state, pie, gantt, timeline, mindmap |
| `$$ math $$` | sazba matematiky z typst |
| kód | syntax highlighting přes syntect po řádcích ([ADR 0016](adr/0016-zvyrazneni-kodu-syntect.md)) |
| tabulky | text v sazbě zarovnaný do mřížky, editovatelný ([ADR 0017](adr/0017-tabulky-v-sazbe-a-advanced-tables.md)) |
| obrázky | `image` crate, líné načítání, cache náhledů |
| `canvas`, `excalidraw`, `drawio` | dokumenty `.canvas`, `.excalidraw(.md)` a `.drawio(.svg)` jako taby: společná scéna kreslená přes Iced canvas, úpravy s ukládáním po každé změně ([ADR 0037](adr/0037-platno-kresby-diagramy-a-ctecka.md)) |
| `agent`, `jira`, `media-import` | panel AI agenta (podproces s vaultem jako pracovním adresářem), blok `jira`, tab Média; jen s globálním povolením ([ADR 0038](adr/0038-integrace-agent-jira-media.md)) |
| `sync` | synchronizace vaultu přes WebDAV (Nextcloud) na pozadí; jen s globálním nastavením ([ADR 0040](adr/0040-synchronizace-webdav.md)); první běh ukáže plán, víc mazání najednou čeká na potvrzení, hesla v klíčence ([ADR 0047](adr/0047-bezpecnost-synchronizace-a-klicenka.md)) |
| `reader` | PDF (`hayro`) a EPUB po kapitolách; anotace v poznámce `<soubor>.anotace.md` ([ADR 0037](adr/0037-platno-kresby-diagramy-a-ctecka.md)) |

## Výkon: cíle

Naměřené hodnoty a postup měření: [PERFORMANCE.md](PERFORMANCE.md).

- Studený start: < 300 ms
- Otevření poznámky: < 16 ms (1 snímek)
- Psaní: latence < 8 ms i u poznámek s 10 000 řádky
- Fulltext: < 50 ms
- Paměť v klidu: < 100 MB

## Zdrojový režim editoru

- **Chytré psaní** (`samar-editor/src/editor/smart.rs`): Enter pokračuje odrážky, číslování,
  zaškrtávátka a citace a na prázdné položce seznam ukončí; Tab a Shift+Tab odsazují řádky;
  psaní závorek a uvozovek je páruje, uzavírající znak se přeskočí a výběr se obalí (`**`, `==`,
  `` ` ``, `[[ ]]`).
- **Hledat a nahradit** (`samar-editor/src/search.rs`, `samar-app/src/app/find.rs`): prostý text nebo
  regulární výraz (crate `regex`, skupiny `$1`), velikost písmen, celá slova. Nahradit vše je jedno undo.
  Psaní dotazu shodu jen zvýrazní a odroluje k ní (`EditorState::reveal`); výběr přesune Enter, F3
  nebo zavření lišty. Víceřádkový výběr při otevření lišty nabídne přepínač „Ve výběru“
  (`Find::scope`). V režimu čtení nahrazení ohlásí, že nejde.
- **Klávesy v editoru** (#213): Home a End jdou na začátek a konec viditelného (zalomeného) řádku,
  Home na prvním řádku odstavce nejdřív za odsazení. PageDown a PageUp na okraji dokumentu
  dojedou na konec a začátek. Stisk, který má akci v mapě kláves (`[keys]`), widget nezpracuje
  (`editor_view::editor` dostává `Keymap`), takže vlastní zkratka platí i s fokusem v editoru.
  Ctrl+K (`code-block`) a Ctrl+D (`select-next`) jsou v mapě kláves. Alt+písmeno nic nevloží.
- **Editační příkazy** (#214, `samar-editor/src/editor/lines.rs`): přesun řádků (Alt+↑/↓),
  duplikace (Ctrl+Shift+D), smazání (Ctrl+Shift+K), komentář `%% %%` (Ctrl+/), nadpis 1–6
  (Ctrl+1–6), odrážky, číslování a úkoly, vložení odkazu (Ctrl+Shift+L; adresa ve schránce obalí
  výběr). Všechny jsou v mapě kláves i v paletě (`palette::EDIT_COMMANDS`) a každý je jedno undo.
  Enter v číslovaném seznamu přečísluje další položky téže úrovně (`History::join_last` je spojí
  s Enterem do jednoho undo). Myš: tažení po dvojkliku rozšiřuje výběr po slovech, tažení výběru
  ho přesune (s Ctrl zkopíruje), vybraný text jde do primárního výběru a prostřední tlačítko ho
  vloží. Historie undo má limit 1000 položek a 8 milionů znaků; linter mění jen změněný úsek
  (`EditorState::replace_text`), ne celý dokument.
- **Odkazy mimo vault** (#215): `samar_md::Document::urls` drží `[text](https://…)`, `<…>`
  a e-mailové autolinky (do indexu nejdou). Ctrl+klik (ve čtení klik) je otevře v systému
  (`system::open_url`: `xdg-open`, na Androidu `Intent.ACTION_VIEW`). Odkaz na soubor, který Samar
  nezobrazí, otevře výchozí aplikace (`system::open_file`). Povolená jsou jen schémata
  `http(s)`, `mailto`, `tel`, `sms`, `geo`, `ftp` a pasivní druhy souborů (obrázky, kancelář
  bez maker, zvuk, video, `zip`), nikdy soubor s právem spuštění. Otevírá se jen na akci uživatele.
- **Zvýraznění** (`samar-md/src/highlight.rs`): zvýrazňuje se po řádcích a mezi řádky se přenáší jen
  stav (frontmatter, blok kódu, matematika, komentář, callout, seznam, prázdný řádek a odsazený
  kód). `Highlighter` si pamatuje stav na konci každého řádku a po úpravě přepočítá změněné řádky
  a dál jen dokud se stav mění. Nadpis Setext (`===`, `---` pod odstavcem) závisí na dalším
  řádku: `Highlighter::run` nahlédne o řádek dopředu a řádek před změněnou oblastí vydá znovu. Do sazby se barvy dostanou
  jako atributy řádků cosmic-textu (`samar-app/src/editor_view/syntax.rs`).
- **Více kurzorů** (`samar-editor/src/editor/multi.rs`): Ctrl+klik a Ctrl+Alt+↑/↓ přidávají
  kurzory, Ctrl+D vybírá další výskyt, Escape je sloučí. Psaní, mazání, Enter a vložení platí na
  všech kurzorech jako jedno undo; undo i redo vrátí všechny kurzory (`Group::extra_before`/`extra_after`).

## Live Preview

Viz [ADR 0012](adr/0012-live-preview-atributy-radku.md). Sazba zůstává jedna a obsahuje celý zdroj,
takže kurzor, výběr, hledání, více kurzorů i undo fungují beze změny. Mění se jen vzhled řádků:

- **Skrývání syntaxe** (`samar-md/src/highlight.rs`, `samar-app/src/editor_view/syntax.rs`):
  `analyze_line` vrací kromě barev i `LineMarks::hidden` (rozsahy `**`, `#`, hranatých závorek…),
  úroveň nadpisu, zaškrtávátko, obrázek a druh bloku. `Styler` je přenese do atributů řádku:
  skrytý úsek má písmo o velikosti 0,01 a průhlednou barvu, nadpisy větší písmo. Řádky
  s kurzorem nebo výběrem (a celé bloky, v nichž kurzor je) ukazují zdroj; při změně se přesází
  jen tyto řádky.
- **Seznamy, citace, odsazený kód** (#217): odrážka `-`, `*`, `+` je průhledná a widget místo ní
  kreslí tečku (`LineMarks::bullet`, `Decor::Dot`). Citace skryje každé `>` a na jeho místě kreslí
  pruh (`LineMarks::quote`), mezery za `>` zůstanou jako odsazení. Odsazený kód (4 mezery nebo
  tabulátor za prázdným řádkem, ne uvnitř seznamu) má panel jako blok kódu.
- **Inline prvky**: autolinky `<https://…>` a `<e-mail>` (skryjí se `<>`), holé adresy `https://`
  a `www.` (bez koncové interpunkce a nepárové `)`), odkazy přes definici `[text][štítek]` a `[text][]`,
  definice `[štítek]: adresa`, závorky v adrese `[a](…_(x))` a `<adresa s mezerami>`. Zpětné lomítko
  před interpunkcí se skryje. HTML na jednom řádku: `mark`, `span`, `font` s barvou, `b`/`strong`,
  `i`/`em`, `s`/`del`/`strike`, `code`/`kbd` a ztlumené `<br>`; ostatní HTML (`div`, `details`,
  `table`, bloky přes víc řádků) zůstává zdrojem.
- **Zaškrtávátka úkolů**: odrážka se skryje, widget nakreslí čtvereček přes průhledný `[ ]`.
  Klik přepíše znak jako jedno undo a kurzor nepřesune.
- **Obrázky**: řádek, který je jen obrázek (`![[obr.png|300]]`, `![alt](cesta)`), se vykreslí na
  místě. `ImageLoader` hledá soubor (`Vault::find_file`: cesta od kořene, jinak nejkratší cesta
  s daným názvem), z hlavičky zjistí rozměry a pixely nechá načíst renderer. Výška řádku se
  rezervuje podle velikosti obrázku (nejvýš šířka editoru a 80 % jeho výšky). Bez sítě, bez SVG;
  chybějící soubor zůstane textem.
- **Bloky**: čára (`---`), blok kódu (orámování, neproporcionální písmo, ohrady jen jako odsazení),
  sbalený frontmatter se shrnutím vlastností a callouty (pruh a titulek podle typu, sbalení `-`/`+`
  a klikem na hlavičku). `Styler::extent` určí rozsah bloku, nesbalené řádky se zmenší na
  rezervovanou výšku a `EditorState::decorations` vrací kresby (`Decor`), které widget nakreslí
  k sazbě. Nový typ bloku = nová varianta `LineBlock` v `samar-md`, výška v `Styler::block_height`
  a kresba v `EditorState::decorations`.
- **Režim** je vlastnost poznámky, viz [Režim poznámky a Current View](#režim-poznámky-a-current-view).
- **Stav tabu** (#211): taby panelu sdílí jeden `EditorState`. `Workspace::show` stav odcházející
  poznámky odloží (`EditorState::park` → `TabState`: `Editor` s historií undo a výběrem, rolování)
  do `Workspace::tab_states` podle cesty a při návratu ho vrátí (`restore`). Stav se drží jen pro
  poznámky v některém tabu (`prune_tab_states`). Jiná poznámka bez stavu začne kurzorem na
  začátku (`load_text`). Změna souboru na disku se načte `replace_text` jako jedna vratná úprava
  (`Editor::set_text`, mění jen rozdílný úsek), historie i rolování zůstanou.

### Režim poznámky a Current View

Režim (`EditorMode`: `Source`, `LivePreview`, `Reading`) se nastaví při zobrazení poznámky
(`Workspace::show`), takže každý panel a každá poznámka má vlastní. Pořadí, kterým se určí:

1. ruční volba v běžící aplikaci (Ctrl+E: Zdroj ↔ Live Preview, Ctrl+Shift+E: čtení a zpět,
   příkazy v paletě); platí jen pro aktivní poznámku a neukládá se,
2. vlastnost `samar-mode: source | live-preview | reading` ve frontmatteru,
3. první platné pravidlo `[[editor.rule]]` v `vault/.samar/config.toml`:

   ```toml
   [editor]
   mode = "live-preview"        # výchozí režim vaultu

   [[editor.rule]]
   folder = "Archiv"            # složka včetně podsložek
   mode = "reading"

   [[editor.rule]]
   pattern = "*.log.md"         # vzor: * v rámci složky, ** přes složky, ? jeden znak;
   mode = "source"              # vzor bez / platí pro název souboru
   ```

4. `[editor] mode`.

**Čtení** používá stejnou sazbu a widgety jako Live Preview. `Styler::is_active` v něm nikdy
nevrací pravdu (žádný řádek neukáže zdroj), `EditorState::edit` zahazuje úpravy a nahrazování,
kurzor se nekreslí a IME se nezapíná. Výběr, kopírování, posun, sbalení calloutů a zaškrtnutí
úkolu fungují dál. Nový typ bloku se pro čtení nepíše zvlášť. Rozhodnutí (#217): čtení zůstává
„Live Preview bez kurzoru a bez rozbalování“, žádný samostatný renderer HTML. Co neumí Live
Preview, neumí ani čtení.

## Odkazy

Rozhodnutí v [ADR 0014](adr/0014-odkazy-dotazy-na-pozadi-a-popupy.md).

- **Rozpoznání cíle** dělá index (`links.dst`, `Index::resolve_link`): přesná cesta, krátký název,
  alias z frontmatteru. UI se na index ptá přes `Indexer::lookup(id, Lookup)` a odpověď přijde jako
  `IndexEvent::Answered`; aplikace (`app/links.rs`) k `id` drží, co s odpovědí.
- **Otevření odkazu:** Ctrl+klik otevře cíl v novém tabu (mimo odkaz přidává kurzor), v režimu
  čtení otevře odkaz prostý klik. Odkaz na `#nadpis` nebo `#^blok` skočí kurzorem na místo
  (`EditorState::goto_fragment`). Nad odkazem je kurzor ruka (ve čtení vždy, jinak s Ctrl).
- **Doplňování** (`app/completion.rs`): po `[[` nabídka poznámek a aliasů (`Index::suggest_notes`,
  fuzzy jako Quick switcher; nejkratší jednoznačný název, při shodě celá cesta), po `#` nadpisů a
  po `#^` bloků s ID (`Index::outline_of`). Alias se vloží jako `[[poznámka|alias]]`; `]]` se
  dopíše jen když chybí. Šipky nahoru a dolů, Enter nebo Tab a Escape ovládají nabídku, dokud je vidět.
- **Embedy:** `![[obrázek.png]]` je obrázek (viz Live Preview); `![[Poznámka]]`,
  `![[Poznámka#Nadpis]]` a `![[Poznámka#^blok]]` samostatně na řádku jsou panel s titulkem a
  začátkem obsahu (`editor_view/embeds.rs`). Obsah se rozebere stejným `Highlighter`em jako
  editor: skryté značky zmizí, nadpisy (i Setext) a záhlaví tabulky jsou tučně, buňky odděluje
  `│`, úkoly mají `□`/`■`, odrážky `•`, citace pruh a obrázek se ukáže názvem. Inline barvy,
  kurzíva a obrázky uvnitř panelu se nekreslí (panel je text s tučnými řádky). Kurzor na řádku
  ukáže zdroj.
- **Náhled po najetí** (`app/preview.rs`): po prodlevě nad odkazem se pod ním ukáže začátek cíle.
  Zapíná se v `config.toml` (výchozí zapnuto, prodleva 500 ms):

  ```toml
  [links]
  preview = true
  preview-delay = 500          # ms, 100 až 5000
  ```

- **Pravý panel** (`app/panel.rs`): zpětné odkazy (seskupené po poznámkách), nepropojené zmínky
  (název nebo alias poznámky napsaný bez odkazu, celá slova, s úryvkem) a odchozí odkazy
  (neexistující cíl je označený). Obnovuje se při změně poznámky a po každé změně indexu.

## Kód

Rozhodnutí v [ADR 0016](adr/0016-zvyrazneni-kodu-syntect.md).

- **Zvýraznění** (`samar-md/src/code.rs`): jazyk z informačního řetězce ohrady (` ```rust `) vybere
  gramatiku syntectu: bash (`sh`, `zsh`), yaml (`yml`), javascript (`js`, `ts`, `jsx`, `tsx`), html,
  rust (`rs`), php, json, python, css, sql, markdown, c, c++, go, java, ruby, diff a další z balíku.
  `ini`, `toml` a `env` (`dotenv`) mají vlastní lexer (`code/config.rs`). Stav parseru nese
  `State::Fence`, takže zvýraznění je přírůstkové a víceřádkové konstrukce (komentáře, řetězce)
  fungují přes řádky. `analyze_line` vrací úseky `Class::Token(Token)`, `SyntaxColors::tokens`
  je převede na barvy z palety `[highlight]` (`style.rs::token_colors`). Neznámý jazyk a blok bez
  jazyka zůstávají v barvě `code`.
- **Hlavička bloku** (`EditorState::decorations`): v Live Preview a ve čtení ukazuje úvodní ohrada
  jazyk (`LineMarks::code_language`) a tlačítko „Kopírovat“ (`Decor::Copy`). Klik v widgetu zapíše
  `EditorState::code_text` do schránky a pošle `Action::Copied`; tlačítko do další akce ukazuje
  „Zkopírováno“. Kurzor v bloku ho rozbalí do zdroje, tlačítko pak zmizí.
- **Ctrl+K** (`Editor::insert_code_block`): vloží prázdný blok s kurzorem uvnitř, s výběrem
  obalí vybrané řádky ohradami. Jedno undo, v režimu čtení se nic neděje.

## Tabulky

Rozhodnutí v [ADR 0017](adr/0017-tabulky-v-sazbe-a-advanced-tables.md).

- **Rozbor** (`samar-md/src/table.rs`): `table_line` rozebere řádek se svislicemi (buňky, escapy
  `\|`, zarovnání oddělovače), `LineMarks::table` ho nese do editoru. Tabulku tvoří záhlaví,
  oddělovač se stejným počtem buněk a souvislé řádky se svislicemi pod ním (`Styler::table_extent`),
  případně řádky `<!-- TBLFM: … -->` hned pod ní.
- **Vykreslení** (`samar-app/src/editor_view/syntax/tables.rs`): v Live Preview a ve čtení jsou
  svislice průhledné, mezery kolem obsahu buněk mají nulovou šířku a každá svislice dostane mezeru
  (`letter_spacing`) do začátku další buňky podle změřených šířek sloupců a zarovnání. Záhlaví je
  tučné, oddělovač je čára, vzorce zmizí; rámeček a mřížku kreslí widget (`Decor::Grid`). Tabulka
  širší než editor zůstane nezarovnaná. Kurzor v tabulce ukáže zdroj neproporcionálním písmem.
- **Úpravy** (`samar_md::edit_table`): Tab a Shift+Tab přecházejí mezi buňkami (na konci přibude
  řádek), Enter do dalšího řádku (na prázdném posledním tabulku opustí). Každý přechod tabulku
  zarovná. Příkazy palety „Tabulka: …“: vložit novou, zarovnat, přidat/smazat/posunout řádek
  a sloupec, zarovnání sloupce, přepočítat vzorce. Akce `table-insert`, `table-format`,
  `table-row-above`, `table-row-below`, `table-row-delete`, `table-row-up`, `table-row-down`,
  `table-column-left`, `table-column-right`, `table-column-delete`, `table-column-move-left`,
  `table-column-move-right`, `table-align-left`, `table-align-center`, `table-align-right`,
  `table-align-none` a `table-formulas` jsou v `[keys]` bez výchozí zkratky.
- **Vzorce** (`samar-md/src/table/formula.rs`): `<!-- TBLFM: $4=$2*$3 :: @>$4=sum(@2..@-1) -->`;
  `@1` je záhlaví, `@>` poslední řádek, `@-1` relativně, `$>` poslední sloupec, rozsahy `..`,
  `+ - * / ^`, funkce `sum`, `mean`, `min`, `max`, `count`, `abs`, `round`, `floor`, `ceil`.
- **Schránka:** Ctrl+V s tabulkou z tabulkového procesoru (řádky s tabulátory) vloží Markdown
  tabulku (`samar_md::table_from_clipboard`), Ctrl+Shift+V vloží text beze změny.

## Lišty a panely

Rozhodnutí v [ADR 0018](adr/0018-listy-osnova-a-obsah.md).

- **Plovoucí lišta nad výběrem** (`app/bars.rs`): popup nad výběrem s tlačítky B, I, S, H, `</>`
  a `[[ ]]`. Značku přidá nebo odebere `samar_md::toggle_wrap` (jedno undo). Stejné úpravy jsou
  v paletě („Formát: …“) a na akcích `format-bold` (Ctrl+B), `format-italic` (Ctrl+I),
  `format-strike`, `format-highlight`, `format-code` a `format-link`.
- **Lišta poznámky:** položky `[[toolbar.item]]` s `label` a jedním z `action` (akce z `[keys]`),
  `insert` (text na místo kurzoru) nebo `open` (poznámka jako wikilink), volitelně `folder`.
  Lišta je nad aktivním editorem, bez položek není vidět.
- **Osnova:** pravý panel přepíná Odkazy | Osnova. Nadpisy jsou z rozboru řádků editoru
  (`Styler::headings`), aktuální sekce je zvýrazněná, klik přesune kurzor (`Action::GotoLine`).
- **Blok `toc`:** ` ```toc ` s volbami `title`, `minLevel`, `maxLevel`, `style: nestedOrderedList`
  (`samar_md::TocOptions`, `toc_items`). V Live Preview a ve čtení je to seznam nadpisů
  (`editor_view/syntax/toc.rs`, `Decor::TocEntry`), klik skočí na nadpis.
- **Matematika** ([ADR 0033](adr/0033-matematika-typst-a-mitex.md)): blok `$$…$$` je pro editor
  blok jazyka `math` (`samar_md::MATH_LANGUAGE`) a jede stejnou cestou jako bloky skriptů
  (`Node::Math`, `Decor::Math`). `samar_render::math` převede LaTeX přes `mitex` na typst, vysází ho
  a vykreslí do RGBA obrázku v barvě textu; `measure` dá rozměry pro výšku řádku. Obrázky drží
  cache v `editor_view/math_cache.rs`. Vzorec, který se nevysází, se zobrazí jako zdroj v barvě chyby.
  **Inline `$…$`** (`LineMarks::math`, `editor_view/syntax/inline_math.rs`): zdroj zůstane v sazbě,
  zprůhlední a mezera za každým znakem (`letter_spacing`, rovnoměrně, aby pozice zůstaly souvislé)
  srovná jeho šířku na šířku vzorce; obrázek (`Decor::Math`) se kreslí přes pozice glyfů. Řádek
  s kurzorem ukazuje zdroj. Vzorec, který se zalomí přes dva řádky, zůstane zdrojem.
- **Mermaid** ([ADR 0034](adr/0034-mermaid-scena-a-iced-canvas.md)): ohrada ` ```mermaid ` je pro editor blok
  jazyka `mermaid` (`samar_md::MERMAID_LANGUAGE`) a jede cestou bloků skriptů (`Node::Mermaid`,
  `Decor::Diagram`). `samar_render::mermaid` diagram naparsuje, rozloží (`layout.rs`, Sugiyama)
  a složí do scény (`Scene`, `render_svg(..).scene`). Editor ji kreslí přes Iced canvas
  (`editor_view/diagram_cache.rs`, geometrie v `canvas::Cache`) v barvách tématu editoru
  (`diagram_cache::theme_of`); `measure` dá rozměry pro výšku bloku a diagram se zmenší do šířky
  okna. Export (`app/diagram.rs`): `Scene::to_svg` a `render_png` (rastrování SVG přes `resvg`).
  Nepodporovaný typ nebo chybný zápis zůstane zdrojem (kódem).
- **Stavový řádek:** počet slov a znaků bez frontmatteru (`samar_md::text_stats`), s výběrem počty
  výběru.

  ```toml
  [toolbar]
  selection = true               # plovoucí lišta nad výběrem

  [[toolbar.item]]
  label = "Úkol"
  insert = "- [ ] "

  [status]
  word-count = true              # počet slov a znaků ve stavovém řádku
  ```

## Metadata a tagy

Rozhodnutí v [ADR 0019](adr/0019-vlastnosti-tagy-a-poznamky-slozek.md).

- **Editor vlastností** (pravý panel, záložka „Vlastnosti“, `app/meta.rs`): každá vlastnost
  frontmatteru s typem (text, číslo, datum, seznam, zaškrtávátko) a polem pro hodnotu. Enter
  hodnotu uloží, zaškrtávátko a změna typu platí hned, „×“ vlastnost odebere, pole „Nová
  vlastnost“ ji přidá. Zápis dělá `samar_md::set_property`/`remove_property` jen na řádcích
  klíče, jako jednu úpravu editoru. Typ je v `.samar/types.toml`, jinak se odhadne z hodnoty.
- **Panel tagů** (záložka „Tagy“): strom vnořených tagů z indexu (`Lookup::Tags`), klik na tag
  ukáže jeho poznámky i s podtagy (`Lookup::TaggedFiles`). „Přejmenovat nebo sloučit“ přepíše
  tag ve všech poznámkách (`samar_index::rename_tag`: text i vlastnost `tags`, podtagy s rodičem,
  velikost písmen se nerozlišuje).
- **Kontextové menu stromu** (pravé tlačítko) je plovoucí u ukazatele (`pointer::right_press`
  hlásí polohu, `floating_menu` z `app/editor_menu.rs`): otevřít v novém tabu, záložka, nová
  poznámka a složka, duplikovat (`Název 1.md`, `Vault::copy_file`), přejmenovat, přesunout do…
  (výběr složky v paletě, `OverlayKind::MoveTarget`), kopírovat cestu, smazat, ikona a barva,
  ukázat ve správci souborů (jen desktop, `system.rs`). Překryvy se chovají jednotně: menu
  (stromu i editoru) zavře klik mimo, Escape i otevření palety nebo dialogu; Escape zavře vždy
  ten nejvrchnější.
- **Nová poznámka:** „+“ v hlavičce stromu a v liště, Ctrl+N (`new-note`) a paleta; složku
  zakládá „+▸“ a akce `new-folder` (bez zkratky). Název se zadává v dialogu uprostřed okna
  (stejně jako přejmenování a potvrzení smazání). Enter z klávesnice Androidu název potvrdí,
  řídicí znaky v názvu se odmítnou. Kontextové menu stromu zakládá ve složce, na kterou se
  kliklo, ostatní cesty podle volby:

  ```toml
  [new-notes]
  location = "root"              # "root", "current" (složka aktivní poznámky), "folder"
  folder = "Inbox"               # pro location = "folder"; chybějící složka se založí
  ```

- **Poznámky složek:** klik na složku otevře `Složka/Složka.md` (nebo `Složka.md` vedle ní), ve
  stromu je poznámka skrytá. Menu složky „Poznámka složky“ ji otevře nebo založí.

  ```toml
  [folder-notes]
  enabled = true
  location = "inside"            # "inside" = Složka/Složka.md, "outside" = Složka.md
  hide = true                    # skrýt poznámku složky ve stromu
  ```

## Úkoly

Rozhodnutí v [ADR 0020](adr/0020-syntaxe-ukolu-stavy-opakovani-zavislosti.md).

- **Syntaxe** (`samar-md/src/task.rs`): řádek seznamu `- [c]` s libovolným znakem stavu
  a metadaty pluginu Tasks: 📅 termín, ⏳ naplánováno, 🛫 začátek, ➕ vytvořeno, ✅ hotovo,
  ❌ zrušeno, priorita 🔺 ⏫ 🔼 🔽 ⏬, 🔁 opakování, 🆔 ID a ⛔ závislosti (ID oddělená čárkou).
- **Stavy** (`task/status.rs`): druh (`todo`, `in-progress`, `done`, `cancelled`, `non-task`)
  a stav po kliknutí. Výchozí: ` ` → `x` → ` `, `/` → `x`, `-` → ` `, `>`, `<`, `?`, `!` jsou
  otevřené, `"` není úkol.
- **Přepnutí** (`task/toggle.rs`, `samar_md::toggle_task`): klik na zaškrtávátko změní stav,
  doplní nebo odebere `✅`/`❌` s dnešním datem a u opakovaného úkolu vloží novou instanci.
- **Opakování** (`task/recurrence.rs`): pravidla Tasks v angličtině (`every 2 weeks on Monday`,
  `every month on the last Friday`, `when done`…); termín nové instance podle pravidla, ostatní
  data posunutá o stejný počet dní.
- **Závislosti:** aplikace drží úkoly vaultu z indexu (`Lookup::Tasks`, `app/tasks.rs`) a editoru
  předává ID otevřených úkolů; blokovaný úkol má zaškrtávátko v barvě varování.
- **Index úkolů:** aplikace drží všechny úkoly vaultu v paměti (`Lookup::Tasks` po každé změně
  indexu) včetně nadpisu sekce; z nich počítá blokování i výsledky bloků `tasks`.
- **Blok ` ```tasks `** ([ADR 0021](adr/0021-dotazy-na-ukoly-a-dialog-ukolu.md)): dotaz v jazyce
  pluginu Tasks (`samar-query/src/tasks.rs`: filtry s `AND`/`OR`/`NOT`, `sort by`, `group by`,
  `limit`, `short mode`, `hide …`, `explain`, `{{query.file.path}}`). V Live Preview a ve čtení
  ho kreslí editor (`editor_view/syntax/task_query.rs`, `Decor::TaskEntry`): skupiny, úkoly se
  zaškrtávátkem a odkazem na poznámku, chyby dotazu a počet. Klik na zaškrtávátko přepne úkol
  (i v jiné poznámce, `Workspace::toggle_task_in_file`), klik na text otevře poznámku na řádku.
- **Dialog úkolu** (`app/task_dialog.rs`, Ctrl+Shift+T): popis, stav, priorita, opakování
  (s kontrolou pravidla), data s kalendářem a rychlými volbami Dnes/Zítra, ID a závislosti.
  Upraví úkol na řádku kurzoru, jinak vytvoří nový. Řádek skládá `samar_md::TaskFields`.
- **Příkazy** (paleta a `[keys]`): `task-edit` (Ctrl+Shift+T), `task-toggle` (Ctrl+L),
  `task-postpone-day`, `task-postpone-week`, `task-priority-up`, `task-priority-down`.
- **Pohledy** ([ADR 0022](adr/0022-pohledy-na-ukoly-a-nastenka-kanban.md), `app/views.rs`): tab
  „Úkoly“ (`tasks-view`, Ctrl+Shift+U, pseudo-cesta `:úkoly`) s přepínačem Seznam | Kanban |
  Kalendář | Agenda a filtrem v jazyce dotazů (pokyny oddělené `;`). Kanban má sloupce podle
  stavu, tagu nebo nadpisu, kalendář měsíc a týden, agenda sekce Po termínu, Dnes, Zítra
  a Příštích 7 dní. Přetažení karty změní stav, tag, sekci nebo termín přímo v poznámce
  (`Workspace::edit_task_in_file`, `samar_md::retag_task_line`, `move_task_to_heading`).
- **Nástěnka Kanban** (`samar-md/src/kanban.rs`, `app/board.rs`): poznámka s `kanban-plugin` ve
  frontmatteru (formát pluginu Kanban) se ukáže jako nástěnka; přetahování karet, zaškrtnutí,
  nové karty a sloupce jako jedna úprava textu editoru, přepínač na Markdown.

- **Čas** ([ADR 0023](adr/0023-pomodoro-a-mereni-casu.md), `app/time.rs`): pohled „Čas“ v tabu
  Úkoly (`time-view`) s Pomodorem (Práce, krátká a dlouhá přestávka; spustit, pauza, přeskočit,
  znovu) a měřením času u úkolů (⏱ na kartách, příkaz `task-track`). Záznamy jsou
  v `.samar/timelog.toml` (`samar_core::TimeLog`), souhrny za dnešek a týden (po dnech
  a úkolech). Stavový řádek ukazuje 🍅 zbývající čas a ⏱ běžící měření.

  ```toml
  [pomodoro]
  work = 25                      # minuty práce
  short-break = 5
  long-break = 15
  long-break-every = 4           # dlouhá přestávka po každých 4 pomodorech
  ```

```toml
[tasks]
done-date = true                 # ✅ datum při dokončení
cancelled-date = true            # ❌ datum při zrušení
recurrence-position = "above"    # nová instance nad ("above") nebo pod ("below") dokončeným

[[tasks.status]]
symbol = "b"
name = "Blokováno"
kind = "todo"                    # todo, in-progress, done, cancelled, non-task
next = "/"                       # stav po kliknutí
```

## Formátování

Rozhodnutí v [ADR 0015](adr/0015-formatovani-html-znacky-barvy-tagu-a-emoji.md).

- **Zvýraznění:** `==text==` (výchozí barva) a `<mark style="background: #RRGGBBAA;">text</mark>`
  (Highlightr). Alt+Shift+1–4 obalí výběr barvou zelená, oranžová, červená, fialová, výběr uvnitř
  zvýraznění ho přebarví, Alt+Shift+- značky odstraní. Akce `highlight-1` až `highlight-4` a
  `highlight-remove` jdou přepsat v `[keys]`; v paletě jsou i „Zvýraznit výběr: …“ a
  „Barva textu: …“. Úpravu počítá `samar_md::decorate` (čistá funkce, jedno undo), podbarvení
  kreslí widget pod sazbou (`EditorState::fill_rects`), písmo na něm je černé nebo bílé podle kontrastu.
- **Barevný text:** `<span style="color: #RRGGBB">` a `<font color="…">`; barva písma se přenáší do
  atributů řádku (`syntax.rs`).
- **Barevné tagy** (`samar_theme::tag_color`): barva z otisku názvu, vnořený tag míchá barvy úrovní,
  výsledek má kontrast WCAG AA proti pozadí.
- **Poznámky pod čarou:** `[^id]` (malé `id`), definice `[^id]:` a inline `^[text]`;
  Ctrl+klik (čtení: klik) přeskakuje mezi odkazem a definicí.
- **Komentáře:** `%% … %%` jsou tlumené, ve čtení zmizí; index je přeskakuje.
- **Emoji:** `samar_core::search_emoji` (crate `emojis`); nabídka po `:dotaz` (`app/completion.rs`) a
  okno „Vložit emoji…“ (Ctrl+Shift+J).

  ```toml
  [formatting]
  colored-tags = true            # každý tag má vlastní barvu
  default-highlight = "yellow"   # barva ==zvýraznění== z [highlight] v theme.toml
  emoji-completion = true        # nabídka emoji po ":"
  ```
