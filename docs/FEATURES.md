# Funkce: náhrada pluginů

Samar nemá pluginy. Každý plugin, který autor v Obsidianu používá nebo plánuje používat,
má v Samaru vestavěný ekvivalent. Sloupec **Fáze** odkazuje na [ROADMAP.md](ROADMAP.md).

## Jádro Obsidianu (core plugins)

| Obsidian | Samar | Fáze |
|---|---|---|
| File explorer | strom souborů, drag & drop, ikony a barvy | 1 |
| Global search, Switcher, Command palette | fulltext (FTS5), quick switcher, paleta příkazů | 1 |
| Backlinks, Outgoing links, Outline, Word count | boční panely, stavový řádek | 2 |
| Tag pane, Properties | panel tagů, editor frontmatteru | 2 |
| Page preview | náhled odkazu po najetí myší (`[links] preview` v `config.toml`) | 2 |
| Bookmarks | záložky | 2 |
| Templates, Daily notes | šablony (viz níže), denní poznámky | 4 |
| Note composer | sloučit/rozdělit poznámky, extrahovat výběr | 4 |
| File recovery | lokální historie verzí souborů | 4 |
| Graph | graf odkazů | 7 |
| Canvas | nekonečné plátno | 8 |
| Bases | pohledy nad poznámkami (tabulka, karty, kanban, kalendář) | 5 |
| Kontrola pravopisu (Editor) | modul `spellcheck`: Hunspell ze systému, návrhy v kontextovém menu, `.samar/slovnik.txt` | 2 |
| Skládání nadpisů a seznamů (Editor) | modul `folding`: Alt+F, `⋯` za sbaleným řádkem, kontextové menu | 2 |
| Zoom (Ctrl+kolečko, Ctrl+=/-/0) | modul `zoom`: velikost písma editoru | 2 |
| Export to PDF, Print, Copy as HTML | modul `export`: PDF přes typst, HTML soubor i do schránky, tisk přes PDF | 2 |

## Komunitní pluginy

| Plugin | Samar | Fáze |
|---|---|---|
| Omnisearch | fulltext s tolerancí překlepů a náhledem výsledků | 1 |
| Homepage | výchozí poznámka při startu (`config.toml`) | 1 |
| Recent Files | panel nedávných souborů | 1 |
| Iconize, File Color | ikony a barvy souborů a složek ve stromu | 1 |
| Current View | výchozí režim (zdroj/live/čtení) podle složky, vzoru nebo frontmatteru (`samar-mode`) | 2 |
| Highlightr | barevné `==zvýraznění==`, Alt+Shift+1–4 | 2 |
| Colored Text | barevný text | 2 |
| Colored Tags | automaticky barevné tagy, vnořené tagy míchají barvu | 2 |
| Easy Codeblock | Ctrl+K vloží blok kódu, tlačítko kopírovat, zvýraznění syntaxe | 2 |
| Advanced Tables | Tab/Enter navigace, zarovnání, vzorce | 2 |
| Table of Contents | blok `toc` a panel osnovy | 2 |
| cMenu | plovoucí formátovací lišta nad výběrem | 2 |
| Note Toolbar | konfigurovatelná lišta (na Androidu nad klávesnicí) | 2 |
| Tasks | úkoly `- [ ]` s daty, opakováním, prioritou a dotazy | 3 |
| TaskNotes | pohledy na úkoly: seznam, kanban, kalendář, agenda, pomodoro, měření času | 3 |
| Kanban | kanban nad `.md` souborem | 3 |
| Linter | formátování při uložení Ctrl+S (pravidla `[linter]` v `config.toml`) | 4 |
| MetaEdit | rychlá úprava frontmatteru, hromadné změny | 4 |
| Dataview | JS bloky (`samar-js`) a dotazovací bloky nad indexem | 5 |
| Advanced Progress Bars, ProgressBar | blok `progress` + `ui.progress()` ve skriptech | 5 |
| Heatmap Tracker | blok `heatmap` + `ui.heatmap()` | 5 |
| Mermaid (vestavěný v Obsidianu) | nativní renderer | 6 |
| Timeline, Chronos | blok `timeline` | 6 |
| Fantasy Statblocks | blok `statblock` (D&D 5e a další) | 6 |
| Map View | mapa poznámek se souřadnicemi ve frontmatteru, OSM dlaždice | 6 |
| Juggl | interaktivní, stylovatelný graf | 7 |
| Radar | radarový pohled na poznámky podle témat a priority | 7 |
| Excalidraw | kreslení, čte `.excalidraw.md` | 8 |
| Claudian (realclaudian) | panel s Claude Code, vault jako pracovní adresář | 9 |
| Jira Issue | blok `jira` (Wasm rozšíření nebo vestavěné) | 9 |
| Remotely Save | synchronizace WebDAV (Nextcloud) | 11 |

## Nainstalované, zatím vypnuté pluginy (také v plánu)

| Plugin | Samar | Fáze |
|---|---|---|
| Home tab | vyhledávací „domovská záložka“ ve stylu prohlížeče | 1 |
| Folder Note | klik na složku otevře její popisnou poznámku | 2 |
| Emoji Toolbar | výběr a vyhledávání emoji (`:` doplňování) | 2 |
| Excel to Markdown Table | vložení tabulky z Excelu, Sheets nebo LibreOffice jako Markdown tabulka | 2 |
| Tag Wrangler | přejmenování a sloučení tagů napříč vaultem, stránky tagů | 2 |
| Calendar | kalendář denních poznámek v bočním panelu | 4 |
| JSON-CSV Importer | import JSON/CSV → poznámky podle šablony | 4 |
| Buttons | blok `button`: spustí příkaz, otevře odkaz nebo vloží šablonu | 5 |
| Multi-Column Markdown | blok `columns`: vícesloupcový layout | 6 |
| Leaflet | interaktivní mapy včetně vlastních obrázků jako podkladu | 6 |
| Diagrams (draw.io) | prohlížení a úprava `.drawio` / `.drawio.svg` | 8 |
| Annotator | čtení a anotace PDF a EPUB | 8 |
| Copilot | AI agenti (Claude Code, Codex, OpenCode) v panelu | 9 |
| Text Generator | AI generování a přepis textu v editoru | 9 |
| Media DB | import filmů, seriálů, her a hudby z veřejných API jako poznámek | 9 |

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
