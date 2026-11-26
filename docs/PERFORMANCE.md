# Výkon

Cíle (z [ARCHITECTURE.md](ARCHITECTURE.md)) a naměřené hodnoty. Měřeno 2026-11-26, `cargo bench`
v režimu `--quick` (criterion), jeden stroj (Xia, 7,6 GB RAM); čísla jsou orientační, ne záruka.

| Cíl | Požadavek | Naměřeno | Stav |
|---|---|---|---|
| Studený start indexu (1000 poznámek) | < 300 ms | 4,4 ms (nezměněno), 52 ms (10 změn), 367 ms (sestavení od nuly, na pozadí) | splněno |
| Psaní (10 000 řádků) | < 8 ms | 1,1 µs (znak + drain), 1,2 µs (psaní + undo) | splněno |
| Fulltext (1000 poznámek) | < 50 ms | 1,8–2,9 ms (včetně překlepu) | splněno |
| Otevření poznámky (jeden snímek) | < 16 ms | 200 řádků: parse 0,47 ms + zvýraznění 3,1 ms | splněno pro běžnou poznámku |
| Otevření poznámky 10 000 řádků | < 16 ms | parse 344 ms, zvýraznění všech řádků 145 ms | **nesplněno** při parsování celé poznámky najednou |
| Paměť v klidu | < 100 MB | neměřeno | otevřené |

## Co z toho plyne

- Parsování a zvýrazňování nejsou na dlouhých poznámkách zadarmo: 10 000 řádků zvýrazněných naráz trvá
  ~145 ms. Editor přepočítává jen změněné řádky (`Highlighter`), takže to postihuje jen otevření extrémně
  dlouhé poznámky; je-li to problém, další krok je líné zvýraznění jen viditelných řádků.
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
