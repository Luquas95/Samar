# Rozšíření

Wasm rozšíření vykreslují vlastní bloky. Ukázkové rozšíření `slova` (zdroj
`extensions/samar-slova`, zkompilované `fixtures/extensions/slova.wasm`) patří do
`.samar/extensions/slova.wasm` a potřebuje `[extensions.slova] read = true`.

```slova
počet: 8
```

Slon, žirafa a slon. Žirafa běží za slonem; slon je pomalý, žirafa rychlá.
Rozšíření počítá slova, která mají aspoň čtyři písmena.
