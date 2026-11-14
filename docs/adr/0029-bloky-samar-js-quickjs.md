# 0029: Bloky `samar-js`: ES modul v QuickJS nad snímkem dat z indexu, výsledky počítá aplikace

- **Stav:** Přijato
- **Datum:** 2026-11-14

## Kontext

Issue 5.1 chce runtime QuickJS s limity, API `vault` (pages, read, search), `here`, `tasks`,
`open()`, blok ` ```samar-js ` s automatickým přepočtem při změně dat, sdílené moduly
z `.samar/scripts/` a chyby přímo v poznámce. ADR 0006 vybralo QuickJS; šablony (ADR 0026)
už mají minimální `samar_script::eval_to_string`. Editor vykresluje bloky `toc` a `tasks`
synchronně ve Styleru z dat, která mu dá aplikace.

## Zvažované varianty

1. **Kde skript běží:** ve Styleru editoru při přestylování, nebo **v aplikaci** s výsledky
   v cache (editor jen sbírá zdroje bloků a kreslí výsledky).
2. **Data pro skript:** dotazy do indexu přes zpětná volání, nebo **snímek** stránek (cesta,
   název, tagy, vlastnosti, čas změny) a úkolů z indexu předaný skriptu jako JSON;
   zpětná volání jen pro čtení poznámky, fulltext a moduly.
3. **Forma skriptu:** výraz (hodnota posledního příkazu), nebo **ES modul** (`import`,
   výstup přes `ui.*`).

## Rozhodnutí

- **Aplikace** (varianta 1b, `app/scripts.rs`): po každé zprávě zjistí zdroje bloků otevřené
  poznámky (`EditorState::script_sources`), spočítá ty bez výsledku a výsledky předá editoru
  (`set_scripts`). Cache je podle (poznámka, zdroj); po nových stránkách nebo úkolech z indexu
  (`IndexEvent::Synced/Updated`) se zahodí a bloky se spočítají znovu. Dokud výsledek není,
  blok ukazuje „Počítám…“. Skript běží na vlákně UI s limitem 1 s a 32 MB.
- **Snímek dat** (varianta 2b): index umí `pages()` (`Lookup::Pages`) a aplikace drží stránky
  v paměti jako úkoly. `vault.read()` čte poznámku z disku (`Vault::resolve_note`, ne skryté
  soubory), `vault.search()` jde do indexu přes `Index::open_read_only`.
- **ES modul** (varianta 3b, `samar_script::run_block`): prelude nastaví `vault.pages({ folder,
  tag, where })` (tag `stav/*` = libovolný podtag), `vault.page()`, `vault.read()`,
  `vault.search()`, `here`, `tasks`, `state`, `open()`, `ui.text()` a `console.log()`.
  Stránka má `path`, `name`, `folder`, `title`, `tags`, `props` (text nebo seznam), `mtime`,
  `size`, `link`, `tag(předpona)` a `hasTag()`. Data jsou zmrazená.
- **Moduly**: `import … from "util"` (i `./util.js`, `lib/x`) načte `.samar/scripts/util.js`;
  cesty ven, absolutní cesty a symbolické odkazy mimo vault se odmítnou. QuickJS je bez modulů
  `std`/`os`, takže skript nemá disk ani síť.
- **Chyby**: výjimka i chyba syntaxe se ukážou v bloku červeně s řádkem bloku a poznámky
  („Chyba na řádku 2 bloku (24. řádek poznámky): ReferenceError: …“); výstup před chybou zůstane.
- **`open()`** jen zaznamená akci; provede se, až skript poběží kvůli akci uživatele
  (tlačítko `ui.button`, issue 5.2). Při automatickém přepočtu se neprovádí, aby blok nepřepínal
  poznámky sám.
- Modul `scripts` (ADR 0009) registruje blok `samar-js`; vypnutý modul ukáže blok jako kód.

## Důsledky

- Pomalý skript (do 1 s) zdrží UI při prvním výpočtu a po změně dat; přesun na vlákno je možný
  později bez změny API.
- Vlastnosti jsou texty z indexu; seznam s jednou položkou vypadá jako text.
- Druhý panel (rozdělený editor) dopočítá bloky, až se aktivuje.
