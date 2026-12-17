# 0006: QuickJS pro skripty, Wasm pro rozšíření

- **Stav:** Přijato
- **Datum:** 2026-10-23

## Kontext

Autor si píše dashboardy v JS přímo v poznámkách (dnes `dataviewjs`). Samar má být
skriptovatelný, ale bez pluginů s přístupem k vnitřku aplikace.

## Zvažované varianty

1. Žádné skripty, jen deklarativní bloky
2. JS engine: QuickJS (`rquickjs`), Boa, V8 (`deno_core`)
3. Jen Wasm (wasmtime / wasmi)
4. Kombinace: QuickJS pro bloky v poznámkách, Wasm pro větší rozšíření

## Rozhodnutí

Varianta 4.

- **QuickJS:** ~1 MB, okamžitý start, JS se píše rovnou do bloku ` ```samar-js `.
- **Wasm Component Model** (wasmtime, wasmi jako fallback): rozhraní ve WIT (`samar:api`),
  libovolný jazyk, výkon, AOT cache.
- Obě cesty používají stejné API (`vault`, `here`, `tasks`, `ui`).

## Důsledky

- Skripty nemají DOM, vrací popis UI (`ui.table`, `ui.progress`…), který Samar vykreslí nativně.
- Sandbox: bez sítě a disku mimo vault, limity času a paměti, oprávnění rozšíření v konfiguraci.
- Existující `dataviewjs` bloky nejsou přímo kompatibilní.

## Doplněk 2026-12-17

Záložní interpret `wasmi` Samar nepoužívá: rozšíření běží jen ve wasmtime
(`samar_script::Extensions`, [ADR 0032](0032-wasm-rozsireni.md)). `wasmi` je v `Cargo.lock` jen
jako nepřímá závislost typstu. Bloky `dataviewjs` se od [ADR 0052](0052-bloky-dataview-a-templater.md)
vykonávají přes vrstvu `dv.*` (část funkcí), takže věta o nekompatibilitě platí jen pro
nepodporované funkce.
