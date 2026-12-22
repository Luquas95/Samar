# Glosář

Jednotné pojmy pro kód, dokumentaci i issues. Sloupec **Kód** uvádí anglický název, kterým se
pojem v kódu označuje: typ, varianta výčtu, modul nebo funkce (`code` = identifikátor existuje).
Kde pojem v kódu vlastní typ nemá, je u něj kurzívou *doporučený název* pro nový kód.

## Obsah

| Pojem | Kód | Význam |
|---|---|---|
| **Vault** | `Vault` | Složka na disku s poznámkami. Jedna instance Samaru pracuje s jedním vaultem. |
| **Poznámka** | *note* | Jeden `.md` soubor ve vaultu. |
| **Příloha** | `attachments` (modul `samar_core::attachments`) | Soubor ve vaultu, který není poznámka (obrázek, PDF, `.excalidraw`…). |
| **Frontmatter** | `Frontmatter` | YAML hlavička poznámky mezi `---`. |
| **Vlastnost** | `Property` | Jeden klíč a hodnota ve frontmatteru. |
| **Tag** | `Tag` | `#tag` v textu nebo položka `tags` ve frontmatteru. Může být vnořený (`#a/b`). |
| **Odkaz** | `Link` | Wikilink `[[…]]` nebo Markdown odkaz na poznámku či přílohu. |
| **Embed** | `LinkKind::Embed` | Vložení obsahu jiné poznámky, sekce, bloku nebo přílohy: `![[…]]`. |
| **Backlink** | `Backlink` | Odkaz z jiné poznámky na aktuální poznámku. |
| **Nepropojená zmínka** | `unlinked_mentions` (`samar-index`) | Výskyt názvu poznámky v textu bez odkazu. |
| **Sekce** | `section_range` | Část poznámky od nadpisu po další nadpis stejné nebo vyšší úrovně. |
| **Blok** | `Block` | Strukturní prvek dokumentu: odstavec, seznam, citace, tabulka, blok kódu… |
| **ID bloku** | `BlockId` | Značka `^id` na konci bloku, cíl odkazu `[[poznámka#^id]]`. |
| **Blok kódu** | `BlockKind::CodeBlock` | Ohraničený blok ` ``` `. Podle jazyka ho může vykreslit renderer. |
| **Úkol** | `Task` | Položka seznamu se zaškrtávacím políčkem `- [ ]`. |
| **Stav úkolu** | `TaskStatus` | Znak v závorkách (`[ ]`, `[x]`, `[/]`…) s druhem (`StatusKind`) a stavem po kliknutí. |
| **Opakování** | `Recurrence` | Pravidlo `🔁 every …`; po dokončení vznikne nová instance úkolu. |
| **Blokovaný úkol** | `blocked` | Otevřený úkol, jehož `⛔` míří na ID (`🆔`) jiného otevřeného úkolu. |
| **Dotaz na úkoly** | `TaskQuery` | Obsah bloku ` ```tasks `: filtry, řazení a seskupení úkolů celého vaultu (jazyk pluginu Tasks). |
| **Dialog úkolu** | `TaskDialog` | Okno pro vytvoření a úpravu úkolu po polích (`TaskFields`). |
| **Pohled na úkoly** | `ViewKind` | Seznam, kanban, kalendář nebo agenda úkolů celého vaultu v tabu „Úkoly“. |
| **Nástěnka** | `Board` | Poznámka ve formátu pluginu Kanban (`kanban-plugin`): sloupce `##` s kartami `- [ ]`. |
| **Pomodoro** | `Pomodoro` | Časovač práce a přestávek (fáze Práce, krátká a dlouhá přestávka). |
| **Záznam času** | `TimeLog` | Změřený čas u úkolů v `.samar/timelog.toml` (poznámka, úkol, od–do). |
| **Šablona** | `samar-template` | Poznámka v `.samar/templates/`, ze které vzniká nová poznámka. |
| **Denní poznámka** | `Period`, `PeriodicNotes` | Poznámka vázaná na datum (den, týden, měsíc), vytvořená ze šablony. |
| **Folder note** | modul `folder-notes` | Poznámka popisující složku, otevře se klikem na složku. |

## Aplikace

| Pojem | Kód | Význam |
|---|---|---|
| **Jádro** | *core* | Funkce, které nejdou vypnout: vault, index, editor, navigace, nastavení, strom, záložky, koš, přílohy, záchranné kopie (doplněk ADR 0009). |
| **Modul** | `Module` | Vestavěná vypínatelná funkce mimo jádro (úkoly, mermaid, kanban…). Viz ADR 0009. |
| **Manifest** | `Manifest` | Popis modulu: id, název, závislosti, výchozí stav. |
| **Registr modulů** | `Registry` | Vestavěné moduly, které jsou zapnuté, a co zaregistrovaly (příkazy, panely, bloky, události). |
| **Rozšíření** | `Extensions` (hostitel v `samar-script`) | Wasm komponenta od uživatele nebo třetí strany, běží v sandboxu. Není to modul. |
| **Skript** | `samar-script`, `run_block` | JS kód v bloku ` ```samar-js ` nebo v šabloně, běží v QuickJS. |
| **Renderer** | `samar-render`, `Decor` | Kód, který vykreslí blok kódu daného jazyka (mermaid, math…) nativně. Společný typ „Renderer“ v kódu není. |
| **Pohled** | `ViewKind` (úkoly) | Zobrazení dat z indexu: seznam, tabulka, kanban, kalendář, graf. |
| **Panel** | `Panel` | Boční část okna (strom souborů, backlinky, osnova…). |
| **Příkaz** | `Command` | Akce spustitelná z palety příkazů nebo zkratkou. |
| **Paleta příkazů** | *command palette* (Android `ui/palette`) | Seznam příkazů s filtrem; v UI vždy „Paleta příkazů“, ne „Příkazy“. |
| **Rychlé otevření** | `quick_switch` (Android `Route.QuickSwitch`) | Otevření poznámky podle názvu nebo cesty (fuzzy). V UI vždy „Rychlé otevření“, ne „rychlé přepínání“. |
| **Hledání** | `search` (Android `Route.Search`) | Fulltext v textu všech poznámek vaultu. V UI „Hledání“ (titulek), „Hledat“ (krátký popisek akce). |
| **Index** | `Index` | SQLite cache metadat a fulltextu. Dá se kdykoli smazat (ADR 0004). |
| **Nastavení** | `Layers` | Hodnoty voleb z `config.toml` (globální + vault). |
| **Schéma nastavení** | `Setting` (seznam voleb) | Definice voleb (typ, výchozí hodnota, popis), ze které se generuje okno Nastavení. |
| **Téma** | `Theme` | Barvy a fonty z `theme.toml`. |
| **Plocha** | `Dashboard` (`samar_core::dashboard`) | Úvodní obrazovka z widgetů v mřížce 12 sloupců, soubor `.samar/dashboards/<název>.toml` ve vaultu (ADR 0058). Hlavní plocha je **plocha Domů** (`home.toml`); nahradila domovský tab. |
| **Widget** | `Widget`, `WidgetKind` | Dlaždice plochy s obsahem jednoho druhu (denní poznámka, úkoly, kalendář, nedávné poznámky, graf, poznámka, blok, hledání, rychlý zápis). Widget modulu se řídí modulem. |
| **Režim úprav plochy** | `Home::editing` | Úprava rozložení plochy: přesun za hlavičku, velikost za roh, odebrání, „Přidat widget“ v nabídce vpravo. |

## Režimy editoru

| Pojem | Kód | Význam |
|---|---|---|
| **Zdroj** | `Source` | Čistý Markdown se zvýrazněním syntaxe. |
| **Live Preview** | `LivePreview` | Syntaxe skrytá mimo řádek s kurzorem, bloky vykreslené na místě. |
| **Čtení** | `Reading` | Plně vykreslený dokument, bez editace. |
| **Blok** | `LineBlock` | Víceřádkový nebo řádkový prvek, který Live Preview vykresluje na místě (čára, blok kódu, frontmatter, callout). Kurzor kdekoli v bloku ho rozbalí do zdroje. |
| **Callout** | `LineBlock::CalloutHeader`, `CalloutBody` | Citace `> [!typ]` s titulkem a volitelným sbalením (`-` sbalený, `+` rozbalený). |

## Nepoužívat

| Ne | Ale | Proč |
|---|---|---|
| plugin | modul / rozšíření | Samar pluginy záměrně nemá (ADR 0009). |
| soubor (pro `.md`) | poznámka | „Soubor“ jen tam, kde jde o souborový systém. |
| dokument (pro `.md`) | poznámka | „Dokument“ jen pro PDF, EPUB, kresby a plátna (fáze 8, `app/docs.rs`). |
| složka vaultu (pro `.samar/`) | konfigurace vaultu | |
