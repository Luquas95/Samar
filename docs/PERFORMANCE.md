# Výkon

Cíle (z [ARCHITECTURE.md](ARCHITECTURE.md)) a naměřené hodnoty. Měřeno 2026-11-26, `cargo bench`
v režimu `--quick` (criterion), jeden stroj (Xia, 7,6 GB RAM); čísla jsou orientační, ne záruka.

| Cíl | Požadavek | Naměřeno | Stav |
|---|---|---|---|
| Studený start indexu (1000 poznámek) | < 300 ms | 4,4 ms (nezměněno), 52 ms (10 změn), 367 ms (sestavení od nuly, na pozadí) | splněno |
| Psaní (10 000 řádků) | < 8 ms | 1,1 µs (znak + drain), 1,2 µs (psaní + undo) | splněno |
| Fulltext (1000 poznámek) | < 50 ms | 1,8–2,9 ms (včetně překlepu) | splněno |
| Otevření poznámky (jeden snímek) | < 16 ms | 200 řádků: parse 0,47 ms + zvýraznění 3,1 ms | splněno pro běžnou poznámku |
| Otevření poznámky 10 000 řádků | < 16 ms | první okno zvýraznění (400 řádků) 5,1 ms; zbytek po dávkách mimo první snímek; (celé zvýraznění najednou 140 ms, parse celé poznámky 326 ms) | splněno pro zvýraznění; parse běží mimo otevření editoru (index) |
| Paměť v klidu | < 100 MB | neměřeno | otevřené |

## Co z toho plyne

- Editor při otevření zvýrazní jen prvních 400 řádků; zbytek dlouhé poznámky se dopočítá po dávkách
  po 500 řádcích každých 20 ms (`Highlighter::update_lazy` a `step`). Do dopočítání jsou řádky
  za oknem bez barev (u 10 000 řádků zhruba desetiny sekundy). Výsledek je stejný jako při
  zvýraznění celé poznámky najednou (testy to porovnávají, i s úpravou uprostřed otevírání).
- Parse celé poznámky (326 ms při 10 000 řádcích) používá index na pozadí, ne otevření editoru.
- Benchmark neměří sazbu textu v Icedu (cosmic-text) ani kreslení; to je třeba měřit v běžící aplikaci.

## Jak měřit

```sh
cargo bench -p samar-index --bench cold_start    # start indexu
cargo bench -p samar-index --bench fulltext      # fulltext
cargo bench -p samar-md --bench open_note        # parse a zvýraznění poznámky
cargo bench -p samar-editor --bench typing       # psaní a undo
```

Přidej `-- --quick` pro rychlé měření. Podle `CLAUDE.md` pouštěj buildy přes `cargo-limited.sh` a nikdy dva naráz.

## Paměť (zatím neměřeno)

Cíl < 100 MB v klidu se měří v běžící aplikaci (potřebuje okno, např. Sway):

```sh
cargo build --release -p samar-app
S=$(mktemp -d); cp -r fixtures/vault $S/vault
XDG_CONFIG_HOME=$S/config target/release/samar $S/vault/README.md &
sleep 10; grep -E 'VmRSS|VmHWM' /proc/$!/status       # klidová a nejvyšší paměť
```

Pro vault s 1000 poznámkami totéž s vaultem z benchmarku `cold_start`. Naměřené hodnoty patří do tabulky výše.
