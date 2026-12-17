# Výkon

Cíle (z [ARCHITECTURE.md](ARCHITECTURE.md)) a naměřené hodnoty. Měřeno 2026-11-26, `cargo bench`
v režimu `--quick` (criterion), jeden stroj (7,6 GB RAM); čísla jsou orientační, ne záruka.

| Cíl | Požadavek | Naměřeno | Stav |
|---|---|---|---|
| Studený start indexu (1000 poznámek) | < 300 ms | 4,4 ms (nezměněno), 52 ms (10 změn), 367 ms (sestavení od nuly, na pozadí) | splněno |
| Psaní (10 000 řádků) | < 8 ms | rope: 1,1 µs (znak + drain); v aplikaci (update + stavový řádek + tvar kurzoru, bez kreslení): ~1–2 ms, viz [Psaní v aplikaci](#psaní-v-aplikaci-včetně-sazby-228); odstavec o 20 000 znacích ~16 ms | splněno pro běžné řádky, dlouhý odstavec ne |
| Fulltext (1000 poznámek) | < 50 ms | 1,8–2,9 ms (včetně překlepu) | splněno |
| Otevření poznámky (jeden snímek) | < 16 ms | 200 řádků: parse 0,47 ms + zvýraznění 3,1 ms; sazba a kreslení v okně neměřeny | logika splněna, celý snímek neověřen |
| Otevření poznámky 10 000 řádků | < 16 ms | první okno zvýraznění (400 řádků) 5,1 ms; zbytek po dávkách mimo první snímek; (celé zvýraznění najednou 140 ms, parse celé poznámky 326 ms) | splněno pro zvýraznění; parse běží mimo otevření editoru (index) |
| Paměť v klidu | < 100 MB | release, testovací vault (38 poznámek), okno 1600×1000: 96 MB s domovským tabem, 100 MB po otevření a úpravě poznámky (z toho ~27 MB vlastní paměti, zbytek namapované knihovny a ovladač GPU); měřeno 2026-12-17 | na hraně |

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

Přidej `-- --quick` pro rychlé měření. Na stroji s málo pamětí omez souběžnost (`-j 2`) a nepouštěj
dva buildy naráz.

## Psaní v aplikaci včetně sazby (#228)

Benchmark `typing_frame_cost` (v `crates/samar-app/src/app.rs`, ignorovaný test) otevře poznámku
v aplikaci a měří průměr z 50 opakování: zprávu `update`, k ní to, co se počítá při vykreslení
(stavový řádek, osnova, dekorace, tvar kurzoru myši), a celý snímek přes `iced_test::Simulator`.

```sh
cargo test --release -p samar-app typing_frame_cost -- --ignored --nocapture
```

Měřeno 2026-12-17, release, stejný stroj. Poznámka s 10 000 řádky (nadpisy, úkoly s odkazy a tagy,
formátování) a poznámka s jedním odstavcem o 20 000 znacích:

| Krok | 10 000 řádků před | po | odstavec před | po |
|---|---|---|---|---|
| stisk (update) | 0,49 ms | 0,73 ms | 17,0 ms | 15,8 ms |
| stisk + počet slov | 10,0 ms | 1,27 ms | 18,7 ms | 17,1 ms |
| osnova | 0,29 ms | 0,70 ms | 0 | 0 |
| dekorace | 0,05 ms | 0,08 ms | 0,01 ms | 0,01 ms |
| stisk + tvar kurzoru myši nad odkazem | 221 ms | 0,85 ms | 19,5 ms | 16,2 ms |
| stisk + pohyb myši (rozbor odkazů) | 221 ms | 217 ms | 19,5 ms | 24,0 ms |
| pohyb kurzoru | 0,07 ms | 0,10 ms | 0,32 ms | 0,59 ms |
| stisk s otevřeným hledáním | 1,62 ms | 1,68 ms | 17,5 ms | 17,6 ms |
| snímek (view + sazba + kreslení, softwarově) | 130 ms | 115 ms | 155 ms | 157 ms |

Rozdíly pod 1 ms jsou šum měření (stroj byl vytížený jinými procesy).

- **Opraveno:** tvar kurzoru myši se zjišťuje při každém překreslení a nad editorem rozebíral po
  každém stisku celou poznámku kvůli odkazům (221 ms). Teď bere jen odkazy už rozebrané pro tuto
  revizi; rozbor proběhne až při pohybu myši nebo stisku Ctrl, tedy jednou po dávce úprav.
- **Opraveno:** počet slov ve stavovém řádku počítal po každé úpravě celý text (10 ms); teď se
  pamatují počty po řádcích a přepočítají se jen změněné řádky.
- **Změřeno, bez úprav:** osnova, dekorace v `mouse_interaction`, hledání po úpravě, průchody řádky
  po zvýraznění a pohyb kurzoru v dlouhém odstavci jsou pod 2 ms na stisk.
- **Známé limity:** první pohyb myši po úpravě v poznámce s 10 000 řádky stojí jeden rozbor
  (~217 ms, u běžné poznámky o 200 řádcích jednotky ms). Stisk v odstavci o 20 000 znacích stojí
  ~16 ms, skoro celé jde na novou sazbu toho jednoho řádku v cosmic-text. Snímek v Simulatoru
  kreslí softwarově (tiny-skia); v okně kreslí GPU, takže číslo je horní odhad, ne cena snímku.


## Paměť

Cíl < 100 MB v klidu se měří v běžící aplikaci (potřebuje okno, např. Sway):

```sh
cargo build --release -p samar-app
S=$(mktemp -d); cp -r fixtures/vault $S/vault
XDG_CONFIG_HOME=$S/config target/release/samar $S/vault/README.md &
sleep 10; grep -E 'VmRSS|VmHWM' /proc/$!/status       # klidová a nejvyšší paměť
```

Pro vault s 1000 poznámkami totéž s vaultem z benchmarku `cold_start`. Naměřené hodnoty patří do tabulky výše.
