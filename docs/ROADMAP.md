# Vývojový plán

Linux je primární platforma, Android přijde po stabilním desktopu, synchronizace jako poslední.
Každá fáze končí bodem **Hotovo, když**, tedy ověřitelným stavem, po kterém se pokračuje dál.
Mapování pluginů na funkce je ve [FEATURES.md](FEATURES.md).

---

## Fáze 0: Základy projektu

### 0.1 Repozitář a nástroje
- [x] Cargo workspace s crates `samar-core`, `samar-md`, `samar-index`, `samar-query`, `samar-editor`, `samar-render`, `samar-script`, `samar-template`, `samar-theme`, `samar-app`
- [x] `rust-toolchain.toml` (stable), `rustfmt.toml`, `clippy.toml`
- [x] GitHub Actions: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`
- [x] Licence, `.gitignore`, `CONTRIBUTING.md`
- [x] Testovací vault `fixtures/vault/` (ukázky všech podporovaných syntaxí)

### 0.2 Okno a téma
- [x] Iced aplikace: prázdné okno, titulek, ikona
- [x] `samar-theme`: načtení `theme.toml`, výchozí AMOLED téma
- [x] Živý reload tématu po uložení souboru
- [x] Vestavěný font Liberation Sans jako výchozí, vlastní font z `theme.toml` + fallback
- [x] Základní layout: levý panel | editor | pravý panel, měnitelná šířka

### 0.3 Prototyp editoru
- [x] Rope buffer (`ropey`), vkládání a mazání textu
- [x] Kurzor, pohyb šipkami, Home/End, Ctrl+šipky po slovech
- [x] Výběr myší i klávesnicí, kopírovat/vyjmout/vložit (Wayland clipboard)
- [x] Undo/redo se slučováním souvislých úprav
- [x] Česká diakritika přes rozložení `cz (qwerty)`, včetně mrtvých kláves ´ a ˇ
- [x] Sazba přes cosmic-text, zalamování řádků, scroll
- [x] Benchmark: psaní v souboru s 10 000 řádky

**Hotovo, když** okno s černo-zeleným tématem jde otevřít, dá se v něm psát česky a undo funguje.

---

## Fáze 1: Vault a navigace

### 1.1 Vault
- [x] Otevření složky jako vaultu, seznam nedávných vaultů
- [x] `.samar/` konfigurace: `config.toml`, `theme.toml`, `templates/`, `scripts/`, `extensions/`, `cache/`
- [x] Čtení a zápis `.md`, atomický zápis (temp soubor + rename)
- [x] Autosave s debounce
- [x] Watcher (`notify`): změny z jiných programů, přejmenování, mazání
- [x] Detekce konfliktu: soubor změněn na disku i v editoru

### 1.2 Index
- [x] `samar-md`: parser CommonMark + GFM s pozicemi
- [x] Rozšíření parseru: wikilinky `[[ ]]`, embedy `![[ ]]`, tagy `#tag/vnořený`, frontmatter
- [x] SQLite schéma: `files`, `links`, `tags`, `props`, `tasks`, `fts`
- [x] Inkrementální indexace (mtime + velikost), paralelně (rayon)
- [x] Index na pozadí bez blokování UI, průběh ve stavovém řádku
- [x] Benchmark: studený start < 300 ms u 1000 poznámek

### 1.3 Strom souborů
- [x] Strom složek a souborů, rozbalování, řazení
- [x] Vytvořit, přejmenovat, smazat (do koše), přesunout
- [x] Drag & drop ve stromu
- [x] Při přejmenování nebo přesunu se aktualizují odkazy ve všech poznámkách
- [x] Ikony souborů a složek (Iconize)
- [x] Barvy souborů a složek (File Color)
- [x] Kontextové menu

### 1.4 Navigace
- [x] Taby, pracovní historie zpět/vpřed (myš button8/9)
- [x] Rozdělení editoru (split vertikálně i horizontálně)
- [x] Quick switcher (Ctrl+O), fuzzy hledání
- [x] Paleta příkazů (Ctrl+P)
- [x] Fulltext (Ctrl+Shift+F): tolerance překlepů, náhled výsledků, zvýraznění shody (Omnisearch)
- [x] Domovská záložka s vyhledáváním (Home tab)
- [x] Homepage při startu
- [x] Nedávné soubory
- [x] Záložky
- [x] Klávesové zkratky konfigurovatelné v `config.toml`

### 1.5 Moduly
- [x] Trait `Module`, `Manifest` (id, název, popis, závislosti, výchozí stav), `ModuleCtx`
- [x] Registr modulů v `samar-core`, inicializace jen zapnutých modulů
- [x] Registrace příkazů, zkratek, panelů, typů bloků a reakcí na události přes `ModuleCtx`
- [x] Sekce `[modules]` v `config.toml`
- [x] Zapnutí a vypnutí za běhu bez restartu, kontrola závislostí
- [x] Bloky vypnutého modulu se zobrazí jako kód
- [x] Cargo features pro vynechání modulů při kompilaci
- [x] Ukázkový modul (např. počet slov) jako vzor pro další

### 1.6 Nastavení
- [x] Schéma voleb (klíč, typ, výchozí hodnota, popis, sekce), registrace z jádra i modulů
- [x] Globální `~/.config/samar/config.toml` + `vault/.samar/config.toml` s předností vaultu
- [x] Zápis přes `toml_edit` se zachováním komentářů
- [x] Živé přenačtení po ruční úpravě, varování u neplatné hodnoty
- [x] Okno Nastavení (Ctrl+,) generované ze schématu, hledání
- [x] Sekce Obecné, Editor, Vzhled, Zkratky, Moduly, Šablony, Soubory + sekce modulů
- [x] Sekce Moduly: přepínače, popisy, závislosti
- [x] Editor zkratek s detekcí kolizí
- [x] Migrace konfigurace při změně schématu

**Hotovo, když** jde otevřít existující vault, procházet ho, hledat v něm a přejmenování souboru neporuší odkazy. Každou funkci mimo jádro jde vypnout v Nastavení.

---

## Fáze 2: Editor

### 2.1 Zdrojový režim
- [x] Zvýraznění Markdown syntaxe
- [x] Inkrementální zvýraznění: přepočítá se od změněného řádku, dokud se stav na konci řádku mění
- [x] Pokračování seznamů a citací na Enter, odsazení Tab/Shift+Tab
- [x] Párování závorek a uvozovek, obalení výběru (`**`, `==`, `` ` ``)
- [x] Hledat a nahradit v poznámce (regex)
- [x] Více kurzorů

### 2.2 Live Preview
- [x] Skrývání syntaxe mimo řádek s kurzorem (tučné, kurzíva, odkazy, nadpisy)
- [x] Inline obrázky
- [x] Blokové widgety na místě, na klik se rozbalí do zdroje
- [x] Zaškrtávací políčka úkolů klikatelná
- [x] Callouty `> [!note]`, sbalitelné

### 2.3 Režim čtení
- [x] Plně vykreslený dokument: Live Preview bez kurzoru a bez rozbalování do zdroje (stejná sazba,
  žádný zvláštní renderer HTML; co neumí Live Preview, neumí ani čtení)
- [x] Výchozí režim podle složky, vzoru nebo frontmatteru (Current View)

### 2.4 Odkazy
- [x] Doplňování `[[` (soubory, nadpisy `#`, bloky `^`)
- [x] Aliasy `[[soubor|text]]`, aliasy ve frontmatteru
- [x] Embedy poznámek, sekcí a obrázků
- [x] Náhled odkazu po najetí myší (Page preview)
- [x] Backlinky a nepropojené zmínky (panel)
- [x] Odchozí odkazy (panel)
- [x] Ctrl+klik otevře v novém tabu

### 2.5 Formátování
- [x] `==zvýraznění==` + barvy přes Alt+Shift+1–4, odstranění Alt+Shift+- (Highlightr)
- [x] Barevný text (Colored Text)
- [x] Barevné tagy, vnořené tagy míchají barvu, kontrast WCAG AA (Colored Tags)
- [x] Poznámky pod čarou `[^1]`
- [x] Komentáře `%% %%`
- [x] Emoji: výběr a doplňování po `:` (Emoji Toolbar)

### 2.6 Kód
- [x] Zvýraznění syntaxe (syntect): bash, yaml, js, html, rust, php, ini, env…
- [x] Tlačítko „kopírovat“
- [x] Ctrl+K vloží blok kódu (Easy Codeblock)

### 2.7 Tabulky
- [x] Nativní vykreslení tabulek
- [x] Tab/Enter navigace, automatické zarovnání, přidat/smazat řádek a sloupec (Advanced Tables)
- [x] Vzorce v tabulkách
- [x] Vložení tabulky z Excelu, Sheets nebo LibreOffice (Excel to Markdown Table)

### 2.8 Lišty a panely
- [x] Plovoucí formátovací lišta nad výběrem (cMenu)
- [x] Konfigurovatelná lišta poznámky (Note Toolbar)
- [x] Osnova (Outline) a blok `toc` (Table of Contents)
- [x] Počet slov a znaků ve stavovém řádku

### 2.9 Metadata a tagy
- [x] Editor frontmatteru (Properties) s typy: text, číslo, datum, seznam, checkbox
- [x] Panel tagů se stromem vnořených tagů
- [x] Přejmenování a sloučení tagů napříč vaultem (Tag Wrangler)
- [x] Folder notes: klik na složku otevře její poznámku (Folder Note)

**Hotovo, když** se dá Samar používat na každodenní psaní místo Obsidianu (bez úkolů, skriptů a diagramů).
Zatím nesplněno: ověří se týdenním používáním v milníku Revize (#231).

---

## Fáze 3: Úkoly

### 3.1 Syntaxe
- [x] `- [ ]`, `- [x]`, vlastní stavy (`- [/]`, `- [-]`…)
- [x] Metadata ve stylu Tasks: 📅 termín, ⏳ naplánováno, 🛫 začátek, ✅ hotovo, ➕ vytvořeno
- [x] Priorita (🔺 ⏫ 🔼 🔽 ⏬)
- [x] Opakování 🔁 (`every week`, `every month on the 1st`…), nová instance po dokončení
- [x] Závislosti mezi úkoly

### 3.2 Práce s úkoly
- [x] Index úkolů napříč vaultem
- [x] Dialog pro vytvoření a úpravu úkolu (datum výběrem z kalendáře)
- [x] Odložení úkolu, rychlé změny priority
- [x] Blok `tasks` s dotazem (filtr, řazení, seskupení)

### 3.3 Pohledy
- [x] Seznam
- [x] Kanban (sloupce podle stavu, tagu nebo nadpisu), drag & drop
- [x] Kanban nad `.md` souborem (Kanban)
- [x] Kalendář (měsíc a týden)
- [x] Agenda (dnes, zítra, týden, po termínu)

### 3.4 Čas
- [x] Pomodoro časovač
- [x] Měření času u úkolu, souhrny za den a týden (TaskNotes)

**Hotovo, když** všechny úkoly ve vaultu jsou vidět na jednom místě a jdou spravovat v kanbanu i kalendáři.

---

## Fáze 4: Šablony a údržba

### 4.1 Šablony
- [x] Šablony v `.samar/templates/`
- [x] Proměnné `{{title}}`, `{{date}}`, `{{date:FORMAT}}`, `{{time}}`, `{{folder}}`, `{{cursor}}`
- [x] Prompty `{{prompt:Otázka}}`, výběr ze seznamu `{{select:a|b|c}}`
- [x] JS v šabloně `{{js: … }}`
- [x] Automatická šablona podle složky
- [x] Vložení šablony do existující poznámky

### 4.2 Denní poznámky
- [x] Denní, týdenní a měsíční poznámky (cesta s datem + šablona)
- [x] Kalendář denních poznámek v bočním panelu (Calendar)

### 4.3 Údržba
- [x] Linter: pravidla v `config.toml`, formátování při uložení (Linter)
- [x] Rychlá úprava a hromadná změna frontmatteru (MetaEdit)
- [x] Sloučit poznámky, extrahovat výběr do nové poznámky (Note composer)
- [x] Lokální historie verzí souborů (File recovery)
- [x] Import JSON/CSV → poznámky podle šablony (JSON-CSV Importer)

**Hotovo, když** se nová poznámka v projektu vytvoří ze šablony automaticky a denní poznámky fungují.

---

## Fáze 5: Skripty a pohledy

### 5.1 QuickJS
- [x] `samar-script`: runtime `rquickjs`, limity času a paměti
- [x] API: `vault` (pages, read, search), `here`, `tasks`, `open()`
- [x] Blok ` ```samar-js `, automatické přepočítání při změně dat
- [x] Sdílené moduly z `.samar/scripts/` (`import`)
- [x] Chybová hlášení přímo v poznámce (řádek, zpráva)

### 5.2 Nativní UI prvky pro skripty
- [x] `ui.table`, `ui.list`, `ui.grid`, `ui.card`, `ui.link`, `ui.header`
- [x] `ui.input`, `ui.button` (interaktivní prvky)
- [x] `ui.progress`: barva podle hodnoty (Advanced Progress Bars, ProgressBar)
- [x] `ui.heatmap` (Heatmap Tracker)
- [x] `ui.chart`: sloupcový, čárový, koláčový

### 5.3 Deklarativní bloky
- [x] Blok `query`: tabulka, seznam nebo karty nad indexem bez psaní JS (Dataview)
- [x] Blok `progress`, blok `heatmap`
- [x] Blok `button`: příkaz, odkaz, vložení šablony (Buttons)
- [x] Pohledy nad poznámkami jako soubory (Bases): tabulka, karty, filtry, vzorce

### 5.4 Wasm
- [x] WIT rozhraní `samar:api`
- [x] wasmtime host, AOT cache modulů
- [x] Oprávnění rozšíření (čtení, zápis, síť) v `config.toml`
- [x] Ukázkové rozšíření v Rustu
- [x] Vlastní typ bloku z Wasm rozšíření

**Hotovo, když** dashboard projektu s průběhem a tabulkou stavů (dnešní `_stav.md`) jde napsat jako `samar-js` blok.

---

## Fáze 6: Renderery

### 6.1 Matematika
- [x] Inline `$…$` a blokové `$$…$$` přes sazbu z typst

### 6.2 Mermaid (nativně)
- [x] Parser společné syntaxe, `%%{init}%%` konfigurace
- [x] Layout engine pro grafy (Sugiyama)
- [x] `flowchart` / `graph`
- [x] `sequenceDiagram`
- [x] `classDiagram`
- [x] `erDiagram`
- [x] `C4Context`, `C4Container`, `C4Component`
- [x] `architecture-beta`
- [x] Další typy podle potřeby (`stateDiagram`, `pie`, `gantt`, `mindmap`, `timeline`)
- [x] AMOLED barvy diagramů z tématu, export do SVG/PNG
- [x] Regresní testy proti vzorkům z vaultu

### 6.3 Další bloky
- [x] `timeline` (Timeline, Chronos)
- [x] `statblock` pro D&D 5e a další systémy (Fantasy Statblocks)
- [x] `columns`: vícesloupcový layout (Multi-Column Markdown)
- [x] Mapa poznámek se souřadnicemi, OSM dlaždice (Map View)
- [x] Interaktivní mapy s vlastním obrázkem jako podkladem (Leaflet)

**Hotovo, když** se všech 306 mermaid bloků z vaultu vykreslí nativně.
Ověřeno jen na 16 ukázkových blocích ve `fixtures/vault/Mermaid.md` (testy); 306 bloků ze skutečného
vaultu v repozitáři nejsou a jejich vykreslení ověřeno není.

---

## Fáze 7: Vizualizace

- [x] Graf odkazů: globální a lokální, filtry, barvy podle tagu nebo složky
- [x] Interaktivní, stylovatelný graf s rozbalováním sousedů (Juggl)
- [x] Radar: poznámky podle témat a priority (Radar)

**Hotovo, když** graf vaultu je plynulý (60 fps) i při 1000 uzlech.
Ověřen jen jeden krok rozvržení pro 1000 uzlů pod 16 ms (test v `samar-graph`); plynulost kreslení
ve skutečném okně změřena není.

---

## Fáze 8: Plátno a dokumenty

- [x] Canvas: nekonečné plátno, karty poznámek, šipky, skupiny (formát `.canvas`)
- [x] Excalidraw: kreslení a čtení `.excalidraw.md` (Excalidraw)
- [x] draw.io: zobrazení a úprava `.drawio` / `.drawio.svg` (Diagrams)
- [x] PDF a EPUB čtečka s anotacemi uloženými v Markdownu (Annotator)

**Hotovo, když** se 8 existujících Excalidraw kreseb otevře a dá se v nich kreslit.
Ověřeno testem `samar-canvas/tests/fixtures.rs` (8 kreseb se otevře, kreslí a znovu načte); zpětné
otevření upravené kresby v Obsidianu ověřeno není.

---

## Fáze 9: Integrace

- [x] Panel s AI agentem (Claude Code, Codex, OpenCode), vault jako pracovní adresář (Claudian, Copilot)
- [x] AI generování a přepis textu v editoru (Text Generator)
- [x] Blok `jira`: stav úkolů z Jiry (Jira Issue)
- [x] Import filmů, seriálů, her a hudby z API jako poznámek (Media DB)

---

## Fáze 10: Android

Nový směr: rozhraní v Kotlinu nad jádrem v Rustu ([ADR 0051](adr/0051-android-kotlin-nad-jadrem-v-rustu.md):
vazby přes `jni`, vault přes přímé cesty s `MANAGE_EXTERNAL_STORAGE`). Do vydání verze v Kotlinu
dostává současná verze v GameActivity jen opravy.

- [x] Build Iced aplikace pro Android (aarch64), podepsané APK, spuštění ověřené na tabletu i telefonu (ADR 0041)
- [ ] Přístup k vaultu (úložiště aplikace / SAF): vault v úložišti aplikace funguje, SAF chybí
- [x] Mobilní layout: šuplík se stromem, jeden panel
- [x] Dotykový editor: výběr textu, kontextové menu, lišta nad klávesnicí (#203)
- [ ] IME: softwarová klávesnice, preedit, našeptávač (na Androidu hotové, ADR 0042; na desktopu
  ověřit s fcitx5, #34)
- [x] Gesta (swipe mezi panely)

---

## Fáze 11: Synchronizace

- [x] WebDAV klient (Remotely Save); testy běží proti lokálnímu serveru, se skutečným Nextcloudem
  ověřeno není
- [x] Inkrementální sync podle hashů a mtime
- [x] Řešení konfliktů (3-way merge textu, jinak kopie souboru)
- [x] Sync na pozadí, stav v UI
- [x] Šifrování volitelně

---

## Průběžně (všechny fáze)

- [x] ADR ke každému zásadnímu rozhodnutí (`docs/adr/`)
- [x] Každá nová funkce mimo jádro jako vypínatelný modul se sekcí v Nastavení

- [x] Testy parseru a indexu proti `fixtures/vault/`
- [x] Benchmarky: start, otevření poznámky, latence psaní, fulltext
- [x] Profilování paměti (cíl < 100 MB v klidu): release v okně 96–100 MB, na hraně cíle (`docs/PERFORMANCE.md`)
- [x] Balíček pro Arch (PKGBUILD), AppImage: `packaging/`, AppImage sestavuje CI na Ubuntu 22.04 (`.github/workflows/appimage.yml`)
- [x] Uživatelská dokumentace
