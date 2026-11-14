# Rozšíření

Wasm rozšíření vykreslují vlastní bloky. Ukázkové rozšíření `slova` (zdroj
`extensions/samar-slova`, zkompilované `fixtures/extensions/slova.wasm`) patří do
`.samar/extensions/slova.wasm`. Číst poznámky smí, až mu to povolíš v globálním nastavení
(`~/.config/samar/config.toml`: `[extensions.slova] read = true` a `sha256` souboru; bez něj
Samar ukáže otisk, který tam patří).

```slova
počet: 8
```

Slon, žirafa a slon. Žirafa běží za slonem; slon je pomalý, žirafa rychlá.
Rozšíření počítá slova, která mají aspoň čtyři písmena.
