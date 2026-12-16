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
