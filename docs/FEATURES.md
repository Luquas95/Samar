# Funkce: náhrada pluginů

Samar nemá pluginy. Každý plugin, který autor v Obsidianu používá nebo plánuje používat,
má v Samaru vestavěný ekvivalent. Sloupec **Stav** říká, jak daleko je (ověřeno v kódu 2026-12-17,
platí pro desktop Linux; omezení Androidu jsou [na konci](#android-verze-v-icedu)):

- **náhrada**: hlavní použití pluginu funguje;
- **základ**: funguje, ale podstatné části chybí (uvedeny);
- **kostra**: jen základ kódu bez použitelného UI.

## Jádro Obsidianu (core plugins)

| Obsidian | Samar | Stav |
|---|---|---|
| File explorer | strom souborů, drag & drop, ikony a barvy | **náhrada** |
| Global search, Switcher, Command palette | fulltext (FTS5), quick switcher, paleta příkazů | **náhrada** |
| Backlinks, Outgoing links, Outline, Word count | boční panely, stavový řádek | **náhrada** |
| Tag pane, Properties | panel tagů, editor frontmatteru | **náhrada** |
| Page preview | modul `link-preview`: náhled odkazu po najetí myší, prodleva `links.preview-delay` | **náhrada** (jen s myší, na dotyku ne) |
| Embedy poznámek (`![[Poznámka]]`, `#Nadpis`, `#^blok`) | panel s obsahem vysázeným jako Live Preview: formátování, barvy, obrázky, úkoly, tabulky, klikatelné odkazy; vnoření do 3 úrovní, cyklus se pozná (#271) | **náhrada**: nejvýš 20 řádků obsahu, bloky skriptů a dotazů zůstanou v panelu kódem, úkoly v panelu nejdou zaškrtnout |
| Bookmarks | záložky | **základ**: jen soubory, bez skupin, nadpisů a uložených hledání |
| Templates, Daily notes | šablony (viz níže), denní poznámky | **náhrada** |
| Note composer | modul `note-composer`: sloučit poznámku do jiné, extrahovat výběr do nové, rozdělit poznámku podle nadpisů nebo v místě kurzoru | **náhrada** |
| File recovery | lokální historie verzí souborů | **náhrada** |
| Graph | graf odkazů s legendou barev | **náhrada** |
| Canvas | nekonečné plátno | **základ**: karty souborů jen úryvek, nejde měnit barvy karet |
| Bases | pohledy nad poznámkami (tabulka, karty, kanban, kalendář) | **základ**: jen blok `base` (tabulka, karty), chybí soubory `.base`, kanban, kalendář |
| Kontrola pravopisu (Editor) | modul `spellcheck`: přibalené slovníky češtiny a angličtiny, návrhy v kontextovém menu, `.samar/slovnik.txt` | **náhrada**, další jazyky přes slovníky ve formátu Hunspellu (`spellcheck.languages`) |
| Skládání nadpisů a seznamů (Editor) | modul `folding`: Ctrl+Alt+F, `⋯` za sbaleným řádkem, kontextové menu | **náhrada**; šipka u nadpisu v okraji chybí (sbalí Ctrl+Alt+F, paleta nebo menu) |
| Zoom (Ctrl+kolečko, Ctrl+=/-/0) | modul `zoom`: velikost písma editoru, pamatuje si ji i po restartu | **náhrada** |
| Export to PDF, Print, Copy as HTML | modul `export`: PDF vlastní sazbou, HTML soubor i do schránky, tisk přes PDF; vlastní bloky a embedy jako jejich výsledek | **základ**: „tisk“ otevře PDF v systémovém prohlížeči (`xdg-open`), tiskový dialog Samar nemá |
| Čísla řádků (Editor) | volba Nastavení → Editor → Čísla řádků | **náhrada** |
| Hotkeys | Nastavení → Zkratky: všechny příkazy palety kromě přepínání modulů, nahrávání klikem, kolize, filtr podle názvu i kláves | **náhrada** |
| Appearance | motivy, písma ze systému, barvy motivu a zvýraznění, efekty; pro vault i pro všechny vaulty | **náhrada**, bez vlastních CSS |
| Hledat a nahradit ve vaultu (Search) | „Hledat a nahradit ve vaultu…“ (`Ctrl+Shift+H`): náhled, potvrzení, vrácení | **náhrada** |

## Komunitní pluginy

| Plugin | Samar | Stav |
|---|---|---|
| Omnisearch | fulltext s tolerancí překlepů a náhledem výsledků | **náhrada** |
| Homepage | výchozí poznámka při startu (`config.toml`) | **náhrada** |
| Recent Files | panel nedávných souborů | **základ**: chybí samostatný panel, nedávné jen ve widgetu plochy Domů a v přepínači |
| Iconize, File Color | ikony a barvy souborů a složek ve stromu | **základ**: jen 10 pevných ikon, chybí sady ikon a vlastní ikona |
| Current View | výchozí režim (zdroj/live/čtení) podle složky, vzoru nebo frontmatteru (`samar-mode`) | **náhrada** |
| Highlightr | barevné `==zvýraznění==`, Ctrl+Alt+1–4 | **náhrada** |
| Colored Text | barevný text | **náhrada** |
| Colored Tags | automaticky barevné tagy, vnořené tagy míchají barvu | **náhrada** |
| Easy Codeblock | Ctrl+K vloží blok kódu, tlačítko kopírovat, zvýraznění syntaxe | **náhrada** |
| Advanced Tables | modul `tables`: Tab/Enter navigace, zarovnání, vzorce (vypnutý = tabulky jsou prostý text) | **náhrada** |
| Table of Contents | blok `toc` a panel osnovy | **náhrada** |
| cMenu | plovoucí formátovací lišta nad výběrem | **náhrada** |
| Note Toolbar | modul `note-toolbar`: lišta nad editorem, tlačítka z formuláře v Nastavení (`[[toolbar.item]]`) | **náhrada** (lišta nad klávesnicí na Androidu je pevná, 14 tlačítek, nejde nastavit) |
| Tasks | úkoly `- [ ]` s daty, opakováním, prioritou a dotazy | **náhrada** |
| TaskNotes | pohledy na úkoly: seznam s hotovými filtry i vlastním dotazem, kanban, měsíc, agenda, pomodoro, měření času | **základ**: úkoly jsou řádky, ne samostatné poznámky s vlastnostmi |
| Kanban | kanban nad `.md` souborem | **náhrada** |
| Linter | formátování při uložení Ctrl+S (pravidla `[linter]` v `config.toml`) | **ano**: pravidla markdownlint s automatickou opravou a stejnými výchozími hodnotami (25 pravidel, ADR 0054; MD018, MD020 a MD037 ve výchozím stavu vypnuté, aby Obsidian ukázal poznámku stejně), čas úpravy; kresby Excalidraw a nástěnky Kanban nemění; pravidla bez opravy (MD001, MD013…) nehlásí |
| MetaEdit | rychlá úprava frontmatteru, hromadné změny | **náhrada** |
| Dataview | bloky `dataview` (DQL) a `dataviewjs` se vykonají bez přepsání souboru; vlastní bloky `query` a `samar-js` | **základ**: DQL umí `TABLE`/`LIST` (i `WITHOUT ID`), `FROM "složka"` a `#tag`, `WHERE`, `SORT`, `GROUP BY`, `FLATTEN`, `LIMIT`; chybí `TASK`, `CALENDAR`, `FROM [[odkaz]]`, inline pole `klíč::` a většina funkcí `dv.*` (ADR 0052) |
| Advanced Progress Bars, ProgressBar | blok `progress` + `ui.progress()` ve skriptech | **náhrada** |
| Heatmap Tracker | blok `heatmap` + `ui.heatmap()` | **základ**: jen počty výskytů, neumí číselné hodnoty vlastností |
| Mermaid (vestavěný v Obsidianu) | nativní renderer | **základ**: 11 typů (flowchart, sequence, class, ER, C4, architecture, state, pie, gantt, timeline, mindmap); ostatní (např. `journey`) zůstanou kódem |
| Timeline, Chronos | blok `timeline` | **základ**: jen seznam událostí, chybí rozsahy, skupiny a interaktivní osa |
| Fantasy Statblocks | blok `statblock` (D&D 5e a další) | **základ**: jen YAML v bloku, chybí bestiář a vlastní layouty |
| Map View | mapa poznámek se souřadnicemi ve frontmatteru, OSM dlaždice | **základ**: jen statický blok, nejde posouvat ani přibližovat myší |
| Juggl | interaktivní, stylovatelný graf | **základ**: rozbalování sousedů funguje, chybí vlastní styly a volba rozložení |
| Radar | radarový pohled na poznámky podle témat a priority | **náhrada** |
| Excalidraw | kreslení, čte `.excalidraw.md` | **základ**: chybí změna barev a stylů, ruční vzhled a obrázky |
| Claudian (realclaudian) | panel s Claude Code, vault jako pracovní adresář | **základ**: každý prompt běží zvlášť, konverzace nenavazuje |
| Jira Issue | modul `jira`: blok `jira` (`key:` nebo `jql:`), přihlášení jen v globálním nastavení | **náhrada**; ověřeno proti zkušebnímu serveru, se skutečnou Jirou neověřeno |
| Remotely Save | modul `sync`: synchronizace WebDAV | **náhrada**; ověřeno proti Nextcloudu v kontejneru, ne proti produkčnímu serveru |
| pluginy pro synchronizaci úkolů s kalendářem (CalDAV) | modul `caldav`: úkoly s termínem jako položky `VTODO` v kalendáři CalDAV, obousměrně | **základ**: jen úkoly, přihlášení heslem (ne OAuth); na počítači ověřeno proti serveru Radicale, na Androidu zatím chybí |

## Nainstalované, zatím vypnuté pluginy (také v plánu)

| Plugin | Samar | Stav |
|---|---|---|
| Home tab, Homepage, Dashboard (Homepage + Dataview) | úvodní stránka s hledáním a přehledem | **náhrada**: plocha Domů z widgetů (ADR 0058) |
| Folder Note | klik na složku otevře její popisnou poznámku | **náhrada** |
| Emoji Toolbar | modul `emoji`: okno „Vložit emoji…“ (Ctrl+Shift+J), doplňování po `:` (volba `formatting.emoji-completion`) | **náhrada** |
| Excel to Markdown Table | vložení tabulky z Excelu, Sheets nebo LibreOffice jako Markdown tabulka (modul `tables`) | **náhrada** |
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
- Pravidla: šablona podle složky (nová poznámka v `Projekty/` → šablona `projekt`),
  formulář v Nastavení u modulu Šablony (`[[templates.rule]]` v `config.toml`).
- Vložení šablony do otevřené poznámky: příkaz „Šablona: vložit do poznámky…“.
- Denní poznámky jsou šablona + cesta s datem (`[daily-notes]`, `[weekly-notes]`, `[monthly-notes]`),
  kalendář je záložka pravého panelu.

## Android (verze v Icedu)

Dnešní Android je stejná aplikace jako desktop, jen s dotykovým ovládáním (ADR 0039, 0041,
0042). Oproti desktopu:

- výchozí vault je v úložišti aplikace; jinou složku („Otevřít jinou složku…“) vybereš
  procházením sdíleného úložiště přímo v aplikaci, systémový dialog tam není. Vault ve sdílené
  složce potřebuje oprávnění „Přístup ke všem souborům“, aplikace o ně při prvním výběru požádá;
- export se ukládá bez dialogu do složky `Download/Samar`, tisk uloží PDF tamtéž; soubor pro
  import JSON/CSV se vybírá stejným procházením; kopírování jako HTML nefunguje;
- vložení obrázku ze schránky a přetažení souboru nejsou;
- klíčenka není, hesla synchronizace zůstávají v souborech nastavení aplikace;
- smazané soubory jdou do `.samar/trash` (koš systému tam není), s `[files] delete-to = "direct"`
  se smažou přímo;
- náhled odkazu po najetí myší tam není k dispozici;
- preedit IME v editoru vidět není, diktování neověřené (#109, #117);
- AI agent spouští program v systému a na Androidu nedává smysl.

Nová aplikace pro Android v Kotlinu (ADR 0051) je rozpracovaná a bude mít menší rozsah
(bez Live Preview, plátna, kreseb, grafu, čtečky, skriptů a integrací). Plochu Domů má stejnou
jako počítač (stejný soubor, widgety a výchozí rozložení; na telefonu dlaždice pod sebou),
jen widget Graf odkazů tam zatím data nemá.
