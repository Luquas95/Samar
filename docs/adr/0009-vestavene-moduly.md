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
