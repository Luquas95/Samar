# Výkon

Cíle (z [ARCHITECTURE.md](ARCHITECTURE.md)) a naměřené hodnoty. Měřeno 2026-11-26, `cargo bench`
v režimu `--quick` (criterion), jeden stroj (7,6 GB RAM); čísla jsou orientační, ne záruka.

| Cíl | Požadavek | Naměřeno | Stav |
|---|---|---|---|
| Studený start indexu (1000 poznámek) | < 300 ms | 4,4 ms (nezměněno), 52 ms (10 změn), 367 ms (sestavení od nuly, na pozadí) | splněno |
| Psaní (10 000 řádků) | < 8 ms | rope: 1,1 µs (znak + drain); v aplikaci (update + stavový řádek + tvar kurzoru, bez kreslení): ~1–2 ms, viz [Psaní v aplikaci](#psaní-v-aplikaci-včetně-sazby-228); první pohyb myši po úpravě 6,7 ms (dřív 217 ms, #272); odstavec o 20 000 znacích ~10 ms na méně vytíženém stroji (16–23 ms na plně vytíženém), z toho ~7 ms tvar a rozvržení řádku v cosmic-text, viz [Rozpad stisku](#rozpad-stisku-v-odstavci-o-20-000-znacích-272) | splněno pro běžné řádky, dlouhý odstavec ne |
| Fulltext (1000 poznámek) | < 50 ms | 1,8–2,9 ms (včetně překlepu) | splněno |
| Otevření poznámky (jeden snímek) | < 16 ms | 200 řádků: parse 0,47 ms + zvýraznění 3,1 ms; sazba a kreslení v okně neměřeny | logika splněna, celý snímek neověřen |
| Otevření poznámky 10 000 řádků | < 16 ms | první okno zvýraznění (400 řádků) 5,1 ms; zbytek po dávkách mimo první snímek; (celé zvýraznění najednou 140 ms, parse celé poznámky 326 ms) | splněno pro zvýraznění; parse běží mimo otevření editoru (index) |
| Paměť v klidu | < 100 MB | release, testovací vault, headless Sway 1600×1000 se softwarovým OpenGL (llvmpipe): 111 MB s otevřenou poznámkou (dřív 115 MB), 117 MB po úpravě; z toho ~55 MB ovladač (LLVM, gallium a jeho halda), ~32 MB kód a data binárky, Rust na haldě ~1 MB; s kreslením přes tiny-skia 52–54 MB; viz [Paměť v klidu](#paměť-v-klidu-272); měřeno 2026-12-19 | splněno bez softwarového OpenGL, s ním ne |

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
- **Známé limity (řeší #272, viz níže):** první pohyb myši po úpravě v poznámce s 10 000 řádky
  stojí jeden rozbor (~217 ms, u běžné poznámky o 200 řádcích jednotky ms). Stisk v odstavci o 20 000 znacích stojí
  ~16 ms, skoro celé jde na novou sazbu toho jednoho řádku v cosmic-text. Snímek v Simulatoru
  kreslí softwarově (tiny-skia); v okně kreslí GPU, takže číslo je horní odhad, ne cena snímku.


## První pohyb myši a dlouhý odstavec (#272)

Měřeno 2026-12-18, release, stejný stroj a benchmark `typing_frame_cost` (50 opakování). Stroj
byl při měření silně vytížený (plný swap, souběžně běžely démony Gradle jiného projektu), takže
i kroky beze změny vyšly zhruba dvakrát dráž než 2026-12-17; rozhodující jsou řády, ne desetiny.

### Pohyb myši po úpravě (10 000 řádků, ~217 ms)

- **Příčina:** `EditorState::link_at` po každé změně revize zavolal `LinkIndex::build` nad celým
  textem: `editor.text()` (celá poznámka jako `String`) a `samar_md::parse`, tedy úplný rozbor
  CommonMarku včetně úkolů, nadpisů, tagů a ID bloků, jen aby našel odkaz pod myší. Rozbor
  celé poznámky s 10 000 řádky stojí přes 200 ms (viz tabulka nahoře, parse 326 ms).
- **Oprava:** odkazy se rozebírají po úsecích (`editor_view/links.rs`). Rozdělení textu na úseky
  je jeden lineární průchod řádky bez rozboru Markdownu; rozebere se jen úsek pod myší a po
  úpravě se rozbor úseků se stejným textem převezme. Úsek začíná řádkem bez odsazení za
  prázdným řádkem nebo nadpisem `#` mimo frontmatter, ohrazený kód, HTML, které prázdný řádek
  neukončí, a komentář `%%`; definice odkazů z celé poznámky se připojí za každý úsek. Test
  porovná výsledek s rozborem celé poznámky nad celým `fixtures/vault/` a nad ukázkami hraničních
  případů (`chunks_match_whole_note_parse_for_fixture_vault`,
  `chunks_give_the_same_links_as_parsing_the_whole_note`).
- **Co zůstává:** po úpravě se pořád jednou zkopíruje celý text a rozdělí na úseky (lineárně,
  řádově jednotky ms u 10 000 řádků). Odstavec bez prázdných řádků a nadpisů je jeden úsek,
  takže myš nad upraveným dlouhým odstavcem stojí rozbor celého odstavce (krok „stisk + odkaz
  v upraveném úseku“). Známé teoretické rozdíly proti rozboru celé poznámky: `%%` uvnitř
  inline kódu nebo odsazeného bloku kódu, který otevře komentář přes hranici úseku, a ohrazený
  blok uvnitř položky seznamu ukončený koncem seznamu bez závěrečné ohrady.

### Stisk v odstavci s 20 000 znaky (~16 ms, cíl 8 ms)

- **Cesta stisku:** `EditorState::sync_lines` nahradí řádek sazby, `Styler::rehighlight_lazy`
  přepočítá zvýraznění řádku a nastaví mu atributy (`BufferLine::set_attrs_list`), pak
  `keep_cursor_visible` zavolá `Buffer::shape_until_cursor`. Tvar řádku cosmic-text drží
  v cache celého řádku (`BufferLine::shape_opt`); jiný text nebo atributy ji zahodí, takže se
  řádek tvaruje jednou za stisk, ne opakovaně.
- **Příčina:** cosmic-text 0.15 neumí přetvarovat jen část řádku. `ShapeLine::build` projde celý
  řádek: `unicode_bidi::BidiInfo::new` nad celým textem, dělení na slova (`unicode-linebreak`)
  a pro každé slovo tvarování přes harfrust s hledáním náhradního písma (`shape_run`). Cena je
  lineární v délce řádku, u 20 000 znaků (~3 200 slov) to je většina z ~16 ms. Pak
  `ShapeLine::layout_to_buffer` znovu zalomí celý odstavec (také lineárně, ale levněji).
- **Úprava:** zapnutá volba `shape-run-cache` cosmic-textu (stejná verze, žádný nový balík):
  tvar slova se pamatuje podle textu a atributů, takže po stisku se znovu tvaruje jen psané
  slovo; bidi, dělení na slova, hledání v cache a rozvržení zůstávají lineární. **Změřeno:**
  cache ušetří jen asi desetinu (tvar řádku 10,3 ms bez ní, 9,2 ms s ní), většina ceny je
  v průchodu celým řádkem, který cosmic-text dělá při každé změně. Cache se uklízí po každém
  průchodu sazbou (`SHAPE_CACHE_AGES` = 32). Úprava uvnitř řádku navíc přepíše řádek sazby na
  místě (`BufferLine::set_text`) místo nového řádku, takže tvar a rozvržení znovu použijí
  své alokace.
- **Měření rozpadu:** benchmark vypíše pro řádek s kurzorem zvlášť „tvar bez cache slov“,
  „tvar s cache slov“ a „rozvržení (layout)“. Rozdíl mezi prvními dvěma je to, co cache ušetří;
  zbytek do „stisk (update)“ je zvýraznění řádku, model a rozvržení. Další zrychlení by
  potřebovalo přírůstkové tvarování v cosmic-text (zásah do knihovny, ne do `vendor/`).

| Krok | 10 000 řádků před | po | odstavec před | po |
|---|---|---|---|---|
| stisk (update) | 0,73 ms | 1,71 ms | 15,8 ms | 23,4 ms |
| stisk + počet slov | 1,27 ms | 2,93 ms | 17,1 ms | 28,3 ms |
| osnova | 0,70 ms | 1,86 ms | 0 | 0 |
| dekorace | 0,08 ms | 0,16 ms | 0,01 ms | 0,01 ms |
| stisk + tvar kurzoru nad odkazem | 0,85 ms | 2,22 ms | 16,2 ms | 17,8 ms |
| **stisk + pohyb myši (rozbor odkazů)** | **217 ms** | **6,69 ms** | 24,0 ms | 20,8 ms |
| stisk + odkaz v upraveném úseku | (nový krok) | 5,43 ms | (nový krok) | 18,2 ms |
| pohyb kurzoru | 0,10 ms | 0,32 ms | 0,59 ms | 1,02 ms |
| stisk s otevřeným hledáním | 1,68 ms | 7,73 ms | 17,6 ms | 16,2 ms |
| snímek (softwarově, nehlídá se) | 115 ms | 355 ms | 157 ms | 284 ms |
| sazba řádku s kurzorem: tvar bez cache slov | (nový krok) | 0,11 ms | (nový krok) | 10,3 ms |
| sazba řádku s kurzorem: tvar s cache slov | (nový krok) | 0,05 ms | (nový krok) | 9,2 ms |
| sazba řádku s kurzorem: rozvržení | (nový krok) | 0,01 ms | (nový krok) | 1,6 ms |

- **Pohyb myši po úpravě v 10 000 řádcích: 217 ms → 6,7 ms.** Cíl 8 ms je splněný i na vytíženém
  stroji.
- **Stisk v odstavci o 20 000 znacích: cíl splněný není (16–23 ms).** Tvar a rozvržení toho
  jednoho řádku v cosmic-text stojí 10,8 ms na stisk, tedy víc, než je cíl, a cache slov ho
  skoro nezkrátí. Zbytek do ceny celého stisku (zvýraznění řádku, model) se na vytíženém stroji
  měřit nedal spolehlivě, u stisku bez sazby (10 000 řádků) je to pod 2 ms. Zrychlit to jde jen
  přírůstkovým tvarováním v cosmic-text (zásah do knihovny), proto kroky se stiskem v řádku
  delším než 10 000 bajtů benchmark **nehlídá** (vypíše je s „(nehlídá se)“). Pohyb myši
  v odstavci přidá ke stisku jen rozbor odkazů odstavce, sám se do cíle vejde; selhává kvůli
  stisku, ne kvůli myši.

### Hlídání cíle

Benchmark `typing_frame_cost` v release selže, když průměr některého hlídaného kroku (stisk,
počet slov, osnova, dekorace, tvar kurzoru, pohyb myši, pohyb kurzoru, hledání) překročí cíl
psaní krát rezervu na šum. Kroky se stiskem v odstavci o 20 000 znacích se nehlídají (příčina
v cosmic-text, viz výše), jen vypisují. Snímek v Simulatoru (softwarové kreslení) a rozpad sazby se jen
vypisují. V ladicím sestavení se jen měří.

```sh
cargo test --release -p samar-app typing_frame_cost -- --ignored --nocapture
SAMAR_PERF_TARGET_MS=8 SAMAR_PERF_MARGIN=1.5 cargo test --release -p samar-app typing_frame_cost -- --ignored --nocapture
SAMAR_PERF_MARGIN=inf cargo test --release -p samar-app typing_frame_cost -- --ignored --nocapture  # jen měření
```

Výchozí práh je 8 ms × 1,5 = 12 ms. Do CI se nepřidává: na sdílených strojích je šum měření
větší než rezerva. Spouští se ručně před změnami editoru a sazby a po nich, na stroji bez jiné
zátěže.

### Nestabilní test skriptů

`samar-script` `block::tests::limits_open_and_sandbox` jednou selhal na zatíženém stroji:
časový limit 50 ms se počítal od vytvoření prostředí QuickJS, takže mohl vypršet už při
spouštění vlastního prelude a chyba pak nebyla „běžel déle“. Limit teď běží až od spuštění
bloku (`run_block`, `OnceLock` s koncem limitu), nekonečná smyčka se přeruší vždy a test
kontroluje přesnou hlášku i to, že chyba nemá řádek. Ostatní testy bloků mají limit 60 s, aby
krátký skript na vytíženém stroji neselhal na čase.

## Rozpad stisku v odstavci o 20 000 znacích (#272)

Měřeno 2026-12-19, release, stejný stroj, méně vytížený než 2026-12-18 (souběžně běželo jen
sestavení jiného projektu). Benchmark `typing_frame_cost` (50 opakování) a jednorázové měření
úseků stisku přes `Instant` (30 stisků; měřicí kód se do repozitáře nedostal). Hodnoty ze dvou až
tří běhů, rozptyl je velký.

| Úsek stisku | ms | Kde |
|---|---|---|
| celý stisk (`update`) | 9,7–10,0 | |
| model, přenos řádku do sazby (`set_text`) | 0,2 | náš kód |
| rozbor řádku pro zvýraznění (`Highlighter::update_lazy`) | 0,6 | náš kód |
| atributy řádku (`attrs_list`: 3 200 úseků přes `AttrsList::add_span`) | 1,3 | náš kód, čas je ve vkládání do `RangeMap` v cosmic-text |
| tvar řádku (`ShapeLine::build`, cache slov naplněná) | 5,5–7,3 | cosmic-text |
| z toho bidi (`BidiInfo::new` nad celým řádkem) | ~1–3 | cosmic-text |
| z toho úseky zvýraznění v klíči cache slov | ~2,5–3 | cosmic-text |
| rozvržení řádku (`layout`) | 0,9–1,0 | cosmic-text |

- **Prověřeno a v pořádku (beze změny):** řádek se tvaruje jednou za stisk (`set_text`
  a `set_attrs_list` jen zneplatní cache, tvar spočítá až `shape_until_cursor`); `unwrap_blocks`
  a úklid cache slov stojí pod 0,01 ms; dvojí rozvržení ani nové sestavení celé sazby při stisku
  nenastává; zvýrazňuje se jen změněný řádek; atributy jsou po úsecích, ne po znacích.
  `Shaping::Basic` by nepomohl: s naším zvýrazněním je pomalejší (10–12 ms místo 6–9 ms), protože
  pro každý znak hledá atributy v `RangeMap`.
- **Cache slov (`shape-run-cache`) dlouhý řádek nezrychlí:** tvar s cache i bez ní vychází
  stejně (5,5 ms bez, 5,9–7,3 ms s ní). Klíč cache pro každé slovo alokuje text, kopíruje
  atributy a hashuje je; to stojí zhruba stejně jako tvarování krátkého slova. U běžných
  řádků (10 000 řádků) šetří zhruba dvě třetiny tvaru (0,09 → 0,03 ms).
- **Závěr:** sazba toho jednoho řádku v cosmic-text 0.15 stojí sama ~7 ms (tvar a rozvržení),
  tedy skoro celý cíl 8 ms; s naším zvýrazněním (~2 ms) to je ~10 ms. Bez zásahu do knihovny
  se do cíle nevejde. Benchmark vypisuje rozpad tvaru: „tvar s cache slov bez bidi“ (`ShapeSpan`
  nad celým řádkem, tedy bez `BidiInfo::new`) a „tvar s cache slov bez zvýraznění“ (jen výchozí
  atributy).
- **Návrhy (zásah do cosmic-text, rozhodnutí o forku nebo příspěvku do knihovny):** přeskočit
  `BidiInfo::new` u řádku bez znaků psaných zprava doleva (~1–3 ms), levnější klíč cache slov bez
  alokace textu a kopie atributů (~2–3 ms), přírůstkové tvarování jen změněných slov (zbytek tvaru).
  Bez zásahu do knihovny by šlo dlouhý odstavec rozdělit na víc sazebních řádků, to je ale změna
  sazby (zalamování na hranicích, kurzor, výběr) a patří do vlastního ADR.

## Paměť

Cíl < 100 MB v klidu se měří v běžící aplikaci (potřebuje okno, např. headless Sway podle
`CONTRIBUTING.md`), s oddělenou konfigurací a daty:

```sh
cargo build --release -p samar-app
S=$(mktemp -d); cp -r fixtures/vault $S/vault; cd $S
HOME=$S/home XDG_CONFIG_HOME=$S/config XDG_DATA_HOME=$S/data XDG_CACHE_HOME=$S/cache \
  XDG_STATE_HOME=$S/state "$OLDPWD"/target/release/samar $S/vault/README.md &
sleep 12; grep -E 'VmRSS|VmHWM|RssAnon|RssFile' /proc/$!/status   # klidová a nejvyšší paměť
# největší položky po mapováních (binárka, knihovny, [heap]):
awk '/^[0-9a-f]+-/{n=($6==""?"[anon]":$6)} /^Rss:/{r[n]+=$2} END{for(n in r) print r[n], n}' \
  /proc/$!/smaps | sort -rn | head -20
```

Pro vault s 1000 poznámkami totéž s vaultem z benchmarku `cold_start`. Naměřené hodnoty patří do tabulky výše.

### Paměť v klidu (#272)

Měřeno 2026-12-19, release, headless Sway 1600×1000, testovací vault, otevřená `README.md`,
12–14 s po startu. Před a po změně se střídavě spouštěly obě binárky, pět běhů každá.

| | před | po |
|---|---|---|
| VmRSS (medián, rozsah) | 114,6 MB (113,8–115,3) | 111,0 MB (110,3–111,9) |
| RssAnon | 34,3–34,9 MB | 32,1–32,3 MB |
| po úpravě poznámky (psaní přes `wtype`) | 118,1 MB | 117,2 MB |

Kde paměť je (po změně, `smaps`):

| Položka | MB | Poznámka |
|---|---|---|
| kód a data binárky `samar` | 31–33 | jen stránky, na které se sáhlo; vliv má velikost binárky |
| `libLLVM` + `libgallium` (Mesa) | ~40 | softwarové OpenGL (llvmpipe): headless Sway nemá GPU, wgpu kreslí přes něj |
| `[heap]` | ~19,6 | skoro celé alokace v C (Mesa/llvmpipe); Rust na haldě po otevření vaultu a poznámky ~1 MB (měřeno počítacím alokátorem v testu) |
| ostatní `[anon]` | ~4,4 | zásobníky vláken (26 vláken), arény alokátoru |
| ostatní knihovny | ~10 | libc, libstdc++, Vulkan, X11, ICU, … |

- **S kreslením přes tiny-skia** (`ICED_BACKEND=tiny-skia`, stejně dopadne `WGPU_BACKEND=vulkan`,
  když Vulkan v headless Swayi nenajde zařízení) je VmRSS 52–54 MB: halda 2,6 MB, místo
  ovladače 12,5 MB sdíleného snímku (`memfd:softbuffer`). Přes 100 MB se tedy aplikace dostane
  jen se softwarovým OpenGL; se skutečnou GPU se paměť ovladače liší podle ovladače
  a v izolovaném testu se změřit nedá.
- **Opraveno:** vestavěné řezy Liberation Sans se registrovaly přes `FontSystem::load_font`
  z Icedu, který data zkopíruje na haldu (`Cow::into_owned`, 1,6 MB, kvůli velikosti v samostatných
  anonymních mapováních). Teď je `SystemFonts::load` přidá do databáze cosmic-textu přímo jako
  odkaz na data v binárce (jen jednou, i když se volá opakovaně).
- **Opraveno:** `SystemFonts` kvůli `resolve` načítal vlastní databázi `fontdb` se všemi
  systémovými písmy, tedy druhé procházení všech souborů písem při startu (929 řezů, 43 ms na
  tomto stroji) a druhý popis řezů v paměti (0,3 MB). Teď si pamatuje jen názvy rodin
  z databáze cosmic-textu; `fontdb` 0.24 vypadl ze závislostí.
- **Prověřeno, beze změny:** index (SQLite) ani syntect v klidu nic podstatného nedrží (Rust
  na haldě ~1 MB, syntect se načte až u bloku kódu). Agresivní vracení paměti alokátorem
  (`MALLOC_TRIM_THRESHOLD_=0`, `MALLOC_MMAP_THRESHOLD_=65536`) RSS nezměnilo, halda tedy
  není nevrácená volná paměť.
- **Návrhy:** binárka z profilu `dist` (LTO, jedna jednotka překladu) je menší, takže i méně
  jejích stránek bude v paměti (neměřeno, sestavení je na tomto stroji paměťově náročné). Na
  strojích bez GPU by tiny-skia místo wgpu přes llvmpipe ušetřil ~55 MB; volba vykreslovací
  cesty je ale rozhodnutí o technologii (ADR), ne levná úprava.
