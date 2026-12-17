# 0024: Registr modulů: čistá registrace, zapnutí v `[modules]`, Cargo feature na modul

- **Stav:** Přijato
- **Datum:** 2026-11-12

## Kontext

ADR 0009 rozhodl, že každá funkce mimo jádro je vestavěný vypínatelný modul s manifestem
a `ModuleCtx`. Issue 1.5 to má zavést; fáze 2 a 3 mezitím přidaly přes deset funkcí
(úkoly, pohledy, čas, nástěnka, obsah, osnova, vlastnosti, tagy, tabulky, Highlightr, lišty,
emoji, náhled odkazů, poznámky složek), které dosud vypnout nešly.

## Zvažované varianty

1. **Modul jako objekt s kódem funkce** (každý modul drží svůj stav a UI a aplikace ho volá),
   nebo **modul jako popis** (manifest a registrace), kterého se aplikace ptá, co je zapnuté.
   Iced aplikace má jeden stav a jednu smyčku zpráv; přesun každé funkce do objektu s vlastním
   UI by znamenal přepsat většinu `samar-app`.
2. **Registrace při inicializaci** (`init(ctx)` jen u zapnutého modulu), nebo **čistá registrace
   `register(&self, ctx)`** volaná u všech modulů a `init` jen pro vedlejší efekty. Registr musí
   vědět, komu patří příkaz nebo panel, i když je modul vypnutý (aby ho skryl).
3. **Cargo features**: vyřadit kód modulu podmíněnou kompilací všude, kde se používá, nebo
   **vyřadit modul z registru** (feature = modul se v binárce neobjeví a nejde zapnout).

## Rozhodnutí

- **Modul jako popis** (varianta 1b). `samar_core::Module`: `manifest()` (id, název, popis,
  závislosti, výchozí stav), `register(&self, &mut ModuleCtx)` (příkazy s výchozí zkratkou,
  panely, jazyky bloků, události), `init`/`shutdown` při zapnutí a vypnutí. Vestavěné moduly
  jsou `Builtin` (manifest + registrační funkce) v `samar-app/src/app/modules.rs`.
- **Čistá registrace** (varianta 2b). `Registry` si registrace spočítá při vytvoření a platí
  jen u zapnutých modulů: `action_enabled` (paleta a zkratky), `panel_enabled` (záložky
  pravého panelu), `blocks` (vykreslované bloky, ostatní jsou kód), `wants` (události).
  Akce a panely, které žádný modul neregistruje, patří jádru a jsou vždy zapnuté.
- **Zapnutí** v `[modules]` v `config.toml` (jinak výchozí stav). Modul se zapnutou závislostí
  na vypnutém modulu zůstane vypnutý s varováním. Za běhu: paleta „Modul: zapnout/vypnout …“;
  zapnutí zapne i závislosti, vypnutí vypne i závislé moduly (popisek příkazu je vyjmenuje).
  Změna se zapíše do `[modules]` přes `toml_edit` (komentáře a pořadí zůstanou).
- **Cargo feature na modul** (varianta 3b, `samar-app/Cargo.toml`, výchozí všechny): vynechaný
  modul není v registru, takže ho nejde zapnout a nic z něj se neukáže. Kód se nevyřazuje.
- Ukázkový modul pro další je `word-count` (počet slov ve stavovém řádku): manifest,
  registrace a jediná kontrola `module_on(WORD_COUNT)`.

## Důsledky

- Každou funkci mimo jádro jde vypnout bez restartu; vypnutý modul nic neukazuje, nereaguje na
  zkratky a jeho bloky jsou kód. Soubory poznámek se nemění.
- Vypnutý modul se neinicializuje, ale jeho kód je v binárce; menší binárku (Android) dají až
  feature-gated části kódu, až bude potřeba.
- Nová funkce = záznam v `modules.rs` a kontrola `module_on` tam, kde se ukazuje.
- Volby modulů v okně Nastavení přijdou s issue 1.6 (schéma voleb).

## Doplněk 2026-12-17

- Vypnutí modulu, na kterém závisí jiný zapnutý modul, si v paletě i v Nastavení → Moduly vyžádá
  potvrzení v dialogu (`Registry::set_enabled` vrací `Toggle::NeedsConfirmation`); po potvrzení
  vypne i závislé moduly, zrušení nic nezmění.
- Volby modulů v okně Nastavení jsou hotové (`ModuleCtx::setting`, ADR 0025). Registr má dnes
  48 modulů, seznam je v [ARCHITECTURE.md](../ARCHITECTURE.md#seznam-modulů).
- `init` a `shutdown` jsou u `Builtin` prázdné; žádný modul zatím vlastní inicializaci nemá.
