# Funkce: náhrada pluginů

Samar nemá pluginy. Každý plugin, který autor v Obsidianu používá nebo plánuje používat,
má v Samaru vestavěný ekvivalent. Sloupec **Stav** říká, jak daleko je (ověřeno v kódu 2026-12-16):

- **náhrada**: hlavní použití pluginu funguje;
- **základ**: funguje, ale podstatné části chybí (uvedeny);
- **kostra**: jen základ kódu bez použitelného UI.

Fáze vývoje jsou v [ROADMAP.md](ROADMAP.md).

## Jádro Obsidianu (core plugins)

| Obsidian | Samar | Stav |
|---|---|---|
| File explorer | strom souborů, drag & drop, ikony a barvy | **náhrada** |
| Global search, Switcher, Command palette | fulltext (FTS5), quick switcher, paleta příkazů | **náhrada** |
| Backlinks, Outgoing links, Outline, Word count | boční panely, stavový řádek | **náhrada** |
| Tag pane, Properties | panel tagů, editor frontmatteru | **náhrada** |
| Page preview | náhled odkazu po najetí myší (`[links] preview` v `config.toml`) | **náhrada** |
| Bookmarks | záložky | **základ**: jen soubory, bez skupin, nadpisů a uložených hledání |
| Templates, Daily notes | šablony (viz níže), denní poznámky | **náhrada** |
| Note composer | sloučit/rozdělit poznámky, extrahovat výběr | **náhrada** |
| File recovery | lokální historie verzí souborů | **náhrada** |
| Graph | graf odkazů | **náhrada** |
| Canvas | nekonečné plátno | **základ**: karty souborů jen úryvek, nejde měnit barvy karet |
| Bases | pohledy nad poznámkami (tabulka, karty, kanban, kalendář) | **základ**: jen blok `base` (tabulka, karty), chybí soubory `.base`, kanban, kalendář |
| Kontrola pravopisu (Editor) | modul `spellcheck`: Hunspell ze systému, návrhy v kontextovém menu, `.samar/slovnik.txt` | **náhrada** |
| Skládání nadpisů a seznamů (Editor) | modul `folding`: Alt+F, `⋯` za sbaleným řádkem, kontextové menu | **náhrada** |
| Zoom (Ctrl+kolečko, Ctrl+=/-/0) | modul `zoom`: velikost písma editoru | **náhrada** |
| Export to PDF, Print, Copy as HTML | modul `export`: PDF přes typst, HTML soubor i do schránky, tisk přes PDF | **náhrada** |

## Komunitní pluginy

| Plugin | Samar | Stav |
|---|---|---|
| Omnisearch | fulltext s tolerancí překlepů a náhledem výsledků | **náhrada** |
| Homepage | výchozí poznámka při startu (`config.toml`) | **náhrada** |
| Recent Files | panel nedávných souborů | **základ**: chybí samostatný panel, nedávné jen na Domů a v přepínači |
| Iconize, File Color | ikony a barvy souborů a složek ve stromu | **základ**: jen 10 pevných ikon, chybí sady ikon a vlastní ikona |
| Current View | výchozí režim (zdroj/live/čtení) podle složky, vzoru nebo frontmatteru (`samar-mode`) | **náhrada** |
| Highlightr | barevné `==zvýraznění==`, Alt+Shift+1–4 | **náhrada** |
| Colored Text | barevný text | **náhrada** |
| Colored Tags | automaticky barevné tagy, vnořené tagy míchají barvu | **náhrada** |
| Easy Codeblock | Ctrl+K vloží blok kódu, tlačítko kopírovat, zvýraznění syntaxe | **náhrada** |
| Advanced Tables | Tab/Enter navigace, zarovnání, vzorce | **náhrada** |
| Table of Contents | blok `toc` a panel osnovy | **náhrada** |
| cMenu | plovoucí formátovací lišta nad výběrem | **náhrada** |
| Note Toolbar | konfigurovatelná lišta (na Androidu nad klávesnicí) | **náhrada** |
| Tasks | úkoly `- [ ]` s daty, opakováním, prioritou a dotazy | **náhrada** |
| TaskNotes | pohledy na úkoly: seznam, kanban, kalendář, agenda, pomodoro, měření času | **základ**: úkoly jsou řádky, ne samostatné poznámky s vlastnostmi |
| Kanban | kanban nad `.md` souborem | **náhrada** |
| Linter | formátování při uložení Ctrl+S (pravidla `[linter]` v `config.toml`) | **základ**: pět pravidel (mezery, prázdné řádky, nadpisy, odrážky, konec souboru) a čas úpravy |
| MetaEdit | rychlá úprava frontmatteru, hromadné změny | **náhrada** |
| Dataview | JS bloky (`samar-js`) a dotazovací bloky nad indexem | **základ**: vlastní syntaxe místo DQL, chybí inline pole `klíč::` (viz #226) |
| Advanced Progress Bars, ProgressBar | blok `progress` + `ui.progress()` ve skriptech | **náhrada** |
| Heatmap Tracker | blok `heatmap` + `ui.heatmap()` | **základ**: jen počty výskytů, neumí číselné hodnoty vlastností |
| Mermaid (vestavěný v Obsidianu) | nativní renderer | **náhrada** |
| Timeline, Chronos | blok `timeline` | **základ**: jen seznam událostí, chybí rozsahy, skupiny a interaktivní osa |
| Fantasy Statblocks | blok `statblock` (D&D 5e a další) | **základ**: jen YAML v bloku, chybí bestiář a vlastní layouty |
| Map View | mapa poznámek se souřadnicemi ve frontmatteru, OSM dlaždice | **základ**: jen statický blok, nejde posouvat ani přibližovat myší |
| Juggl | interaktivní, stylovatelný graf | **základ**: rozbalování sousedů funguje, chybí vlastní styly a volba rozložení |
| Radar | radarový pohled na poznámky podle témat a priority | **náhrada** |
| Excalidraw | kreslení, čte `.excalidraw.md` | **základ**: chybí změna barev a stylů, ruční vzhled a obrázky |
| Claudian (realclaudian) | panel s Claude Code, vault jako pracovní adresář | **základ**: každý prompt běží zvlášť, konverzace nenavazuje |
| Jira Issue | blok `jira` (Wasm rozšíření nebo vestavěné) | **náhrada** |
| Remotely Save | synchronizace WebDAV (Nextcloud) | **náhrada** |

## Nainstalované, zatím vypnuté pluginy (také v plánu)

| Plugin | Samar | Stav |
|---|---|---|
| Home tab | vyhledávací „domovská záložka“ ve stylu prohlížeče | **náhrada** |
| Folder Note | klik na složku otevře její popisnou poznámku | **náhrada** |
| Emoji Toolbar | výběr a vyhledávání emoji (`:` doplňování) | **náhrada** |
| Excel to Markdown Table | vložení tabulky z Excelu, Sheets nebo LibreOffice jako Markdown tabulka | **náhrada** |
| Tag Wrangler | přejmenování a sloučení tagů napříč vaultem, stránky tagů | **základ**: přejmenování a sloučení funguje, chybí stránky tagů |
| Calendar | kalendář denních poznámek v bočním panelu | **náhrada** |
| JSON-CSV Importer | import JSON/CSV → poznámky podle šablony | **náhrada** |
| Buttons | blok `button`: spustí příkaz, otevře odkaz nebo vloží šablonu | **náhrada** |
| Multi-Column Markdown | blok `columns`: vícesloupcový layout | **základ**: sloupce umí jen nadpisy, seznamy a odstavce |
| Leaflet | interaktivní mapy včetně vlastních obrázků jako podkladu | **základ**: podkladový obrázek funguje, mapa ale není interaktivní (posun, zoom) |
| Diagrams (draw.io) | prohlížení a úprava `.drawio` / `.drawio.svg` | **základ**: jen základní tvary, chybí úprava stylů a knihovny tvarů |
| Annotator | čtení a anotace PDF a EPUB | **základ**: anotace jen v Markdownu, chybí zvýrazňování v PDF, EPUB jen text |
| Copilot | AI agenti (Claude Code, Codex, OpenCode) v panelu | **základ**: jednorázové prompty agentovi, chybí chat a dotazy nad vaultem |
| Text Generator | AI generování a přepis textu v editoru | **základ**: jen úprava výběru agentem, chybí šablony promptů |
| Media DB | import filmů, seriálů, her a hudby z veřejných API jako poznámek | **základ**: chybí knihy a vlastní šablony poznámek, filmy jen z Wikidata |

## Šablony

- Soubory v `vault/.samar/templates/`, obyčejný Markdown.
- Proměnné: `{{title}}`, `{{date}}`, `{{date:YYYY-MM-DD}}`, `{{time}}`, `{{folder}}`, `{{cursor}}`.
- Prompty: `{{prompt:Název projektu}}` se zeptá při vytvoření, `{{select:a|b|c}}` nabídne výběr.
- JS v šabloně: `{{js: ... }}` (QuickJS, stejné API jako bloky).
- Pravidla: šablona podle složky (nová poznámka v `DEV_PROJECTS/` → šablona `projekt`),
  `[[templates.rule]]` v `config.toml`.
- Vložení šablony do otevřené poznámky: příkaz „Šablona: vložit do poznámky…“.
- Denní poznámky jsou šablona + cesta s datem (`[daily-notes]`, `[weekly-notes]`, `[monthly-notes]`),
  kalendář je záložka pravého panelu.
