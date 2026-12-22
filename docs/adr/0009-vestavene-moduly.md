# 0009: Vestavěné vypínatelné moduly místo pluginů

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Samar nemá pluginy, všechno je vestavěné. Funkcí bude hodně (úkoly, kanban, mermaid, mapy,
statblocky, Excalidraw…) a ne každý uživatel chce všechny. Nepoužívané funkce nesmí
zpomalovat start ani zabírat paměť.

## Zvažované varianty

1. Všechny funkce vždy zapnuté
2. Pluginy třetích stran (jako Obsidian)
3. Vestavěné moduly s jednotným rozhraním, vypínatelné za běhu
4. Varianta 3 + Cargo features pro vynechání modulů při kompilaci

## Rozhodnutí

Varianta 4.

- Každá funkce je **modul**: id, název, popis, závislosti na jiných modulech, příkazy,
  panely, typy bloků, sekce nastavení a výchozí stav.
- Moduly se zapínají a vypínají v `config.toml` (`[modules]`) nebo v Nastavení → Moduly.
- Vypnutý modul se neinicializuje. Neregistruje příkazy ani renderery a nespotřebovává čas
  při startu.
- Bloky vypnutého modulu se zobrazí jako obyčejný kód. Soubory se nemění.
- Cargo features umožní sestavit odlehčenou binárku, např. pro Android.

## Důsledky

- Rychlost nezávisí na počtu funkcí, jen na počtu zapnutých.
- Jádro (vault, editor, index, navigace) není modul a vypnout nejde.
- Moduly mezi sebou komunikují jen přes definované rozhraní, ne přímými závislostmi.
- Rozdíl proti pluginům: moduly jsou součástí kódu Samaru, žádný cizí kód s plným přístupem.
  Cizí kód smí jen jako Wasm rozšíření v sandboxu (viz [0006](0006-quickjs-a-wasm.md)).

## Doplněk (2026-12-16): co patří do jádra

Revize 23 (#227) prošla funkce, které nejsou moduly. Do jádra patří navigace ve vaultu,
proto se nevypínají:

- **strom souborů** včetně ikon a barev souborů a složek (`.samar/tree.toml`): bez
  nastavených ikon a barev se nic navíc nevykresluje;
- **záložky** a **nedávné soubory**: seznamy cest ve stavu vaultu, bez vlastní inicializace;
- **domovský tab**: náhradní obsah prázdného editoru;
- **fulltext**: běží nad indexem, který je jádro (ADR 0004), a je hlavní cestou k poznámkám.

Kritérium: modulem je funkce, která něco přidává do poznámek nebo editoru (bloky, panely,
lišty, příkazy) nebo stojí čas či paměť při startu. Funkce, bez kterých nejde ve vaultu
najít a otevřít poznámku, jsou jádro. Volby, které jsou seznamy tabulek (vlastní stavy úkolů
`[[tasks.status]]`, položky lišty `[[toolbar.item]]`, pravidla šablon a režimů), zůstávají
v `config.toml`; Nastavení je zatím neumí upravovat a popis sekce na ně odkazuje.

## Doplněk 2026-12-17

Co dnes platí v kódu:

- **Nastavení seznamy umí:** sekce Seznamy upravuje `[[toolbar.item]]`, `[[editor.rule]]`,
  `[[templates.rule]]`, `[[tasks.status]]` a `[extensions]` jako TOML přímo v okně
  (`samar-app/src/app/settings.rs`, `samar_core::settings::read_block`/`write_block`). Poslední věta
  doplňku z 2026-12-16 už neplatí.
- **„Vypnutý modul se neinicializuje“** platí jen formálně: `Module::init` a `shutdown` jsou
  u jediné implementace `Builtin` prázdné. Vypnutí jsou kontroly `Samar::module_on` v `samar-app`
  a filtr registru (příkazy, zkratky, panely, bloky jako kód). Kód modulu je v binárce vždy.
- **Cargo features** modul jen vyřadí z registru (`cfg!(feature = …)`), kód se zkompiluje stejně;
  lehčí binárku pro Android tím nedostaneme.
- **„Moduly komunikují jen přes definované rozhraní“:** moduly nemají vlastní kód, který by spolu
  mohl mluvit; aplikace se registru ptá, co je zapnuté. Události (`ModuleEvent`) se registrují,
  používá se jen `IndexUpdated`.
- **Potvrzení vypnutí:** vypnutí modulu, na kterém závisí jiný zapnutý, si v paletě i v Nastavení
  vyžádá potvrzení a pak vypne i závislé moduly.
- **Vypnutý modul Tabulky** dělá z tabulek prostý text (bez mřížky, bez Tab/Enter mezi buňkami
  a bez převodu vložené tabulky ze schránky). Výjimkou je náhled embedu poznámky, který řádky
  tabulky dál ukazuje s buňkami oddělenými „│“.
- Do jádra (bez modulu) patří navíc: koš a pohled „Smazané a historie“, záchranné kopie, přílohy
  (schránka, přetažení), obrázky z internetu (`images.network`), hromadné operace a jejich
  vrácení, lišta nad klávesnicí na dotykových zařízeních.
- Seznam 48 modulů je v `builtin()` v `samar-app/src/app/modules.rs` a v
  [ARCHITECTURE.md](../ARCHITECTURE.md#seznam-modulů).

## Doplněk 2026-12-22: plocha Domů

Plocha Domů z widgetů (ADR 0058, #297) nahradila domovský tab a patří do jádra stejně jako on:
je to obsah prázdného editoru a nese hledání a novou poznámku. Moduly jsou jednotlivé widgety
(Denní poznámka → `daily-notes`, Úkoly → `tasks`, Kalendář → `calendar`, Graf → `graph`):
vypnutý modul svůj widget v nabídce „Přidat widget“ nenabízí (místo toho „Zapnout modul“)
a widget už na ploše ukáže jen nabídku zapnout modul.
