# 0032: Wasm rozšíření: komponenty podle WIT `samar:api` ve wasmtime, oprávnění v `config.toml`, bloky vracejí uzly jako `samar-js`

- **Stav:** Přijato
- **Datum:** 2026-11-14

## Kontext

Issue 5.4 chce WIT rozhraní `samar:api`, host na wasmtime s AOT cache modulů, oprávnění
rozšíření (čtení, zápis, síť) v `config.toml`, ukázkové rozšíření v Rustu a vlastní typ bloku
z rozšíření. ADR 0006 vybralo Wasm Component Model a wasmtime; bloky skriptů a jejich vykreslení
už existují (ADR 0029, 0030).

## Zvažované varianty

1. **Výstup bloku:** vlastní WIT typy pro každý UI prvek, nebo **JSON uzlů** ve stejném tvaru
   jako výstup `samar-js` (jeden vykreslovač, stejné prvky).
2. **AOT cache:** vlastní `Component::serialize`/`deserialize` (je `unsafe`, workspace ho
   zakazuje), nebo **cache wasmtime** (bezpečné API, kontrola verze a nastavení).
3. **Kde je cache:** ve vaultu (`.samar/cache`), nebo **ve složce uživatele**
   (`$XDG_CACHE_HOME/samar/wasm`). Vault může být sdílený nebo synchronizovaný a podvržený
   zkompilovaný kód by se spustil bez ověření.
4. **Síť:** vlastní HTTP funkce hostu (další závislost), nebo **WASI sockets** jen
   s oprávněním `network`.

## Rozhodnutí

- **WIT `samar:api`** (`crates/samar-script/wit/samar-api.wit`): rozšíření importuje `host`
  (`pages`, `read-note`, `write-note`, `log`) a exportuje `blocks` (`languages`, `render`).
  `render` vrací JSON pole uzlů jako `samar-js` (varianta 1b).
- **Host** (`samar_script::Extensions`, feature `wasm`): wasmtime 38 s Component Model,
  WASI p2 bez souborů, proměnných a standardních vstupů; každé vykreslení má vlastní instanci
  s palivem (čas) a limity (64 MB paměti, počty instancí, tabulek a pamětí).
- **Cache** wasmtime (varianta 2b) ve složce uživatele (varianta 3b).
- **Oprávnění** `[extensions.název] read, write, network` (výchozí nic) platí jen z globálního
  `config.toml` uživatele a jen spolu se `sha256` souboru rozšíření: cizí vault si oprávnění
  nepovolí sám (jeho `[extensions]` jen vypíná, `enabled = false`) a podvržený soubor se stejným
  názvem oprávnění nedostane. Bez otisku Samar ukáže, jaký doplnit. `read` a `write` hlídá host
  (jen `.md` mimo skryté složky, zápis ověřuje, že složka zůstává ve vaultu i po založení),
  `network` zapne WASI sockets (varianta 4b). Změna `config.toml` se projeví hned.
- **Bloky**: rozšíření v `.samar/extensions/*.wasm` hlásí jazyky; editor je vykresluje stejně
  jako `samar-js` (cache, přepočet po změně dat, chyby v bloku). Modul `extensions`
  (závisí na `scripts`).
- **Ukázka** `extensions/samar-slova` (Rust, wit-bindgen, cíl `wasm32-wasip2`): blok
  ` ```slova ` s tabulkou a grafem nejčastějších slov; zkompilovaná v `fixtures/extensions/`.
  Linker zapíná `wasi:cli/exit.exit-with-code`, které volá std nového Rustu.

## Důsledky

- Rozšíření nemají přístup k vnitřku aplikace, jen k API; bez oprávnění neuvidí poznámky.
- První načtení rozšíření ho kompiluje (desetiny sekundy), další jen načte z cache.
- wasmtime zvětšuje binárku a dobu sestavení; Android build může feature `wasm` vypnout.
