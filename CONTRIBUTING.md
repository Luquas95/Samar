# Jak přispívat

## Předpoklady

- Rust stable (verze podle `rust-toolchain.toml`, minimální podle `rust-version` v `Cargo.toml`)
- `rustfmt` a `clippy`

## Build a kontroly

```sh
cargo build                                              # celý workspace
cargo run -p samar-app                                   # spustí aplikaci (binárka `samar`)
SAMAR_THEME=cesta/k/theme.toml cargo run -p samar-app    # s vlastním tématem (jinak ~/.config/samar/theme.toml)
cargo fmt --all                                          # formátování
cargo clippy --workspace --all-targets -- -D warnings    # lint
cargo test --workspace                                   # testy
```

Stejné kontroly běží v CI (`.github/workflows/ci.yml`) na každý push do `main` a na každý pull request.
PR se slučuje jen se zelenou CI. Akce v CI jsou připnuté na SHA commitu. Aktualizace verzí
závislostí z Dependabotu jsou pozastavené (`open-pull-requests-limit: 0`, #199); bezpečnostní
upozornění běží dál. CI překládá jen desktop, ne Android.

Volitelně lze zapnout hooky [pre-commit](https://pre-commit.com) (`.pre-commit-config.yaml`):
před commitem `gitleaks` ve staged změnách a `cargo fmt --check`, před pushem `gitleaks`
v commitech, které ještě nejsou na serveru. Potřebují `gitleaks` v `PATH`.

```sh
pre-commit install --hook-type pre-commit --hook-type pre-push
```

## Struktura

Popis crates a jejich odpovědností je v [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Základní pravidla:

- Na Iced smí záviset jen `samar-app`, ostatní crates jsou čistá logika.
- Každá funkce mimo jádro je vypínatelný modul se sekcí v Nastavení ([ADR 0009](docs/adr/0009-vestavene-moduly.md)):
  manifest a registrace v `crates/samar-app/src/app/modules.rs`, kontrola `module_on` tam, kde se
  funkce ukazuje. Vzor je modul `word-count`.
- Zásadní rozhodnutí (technologie, datový formát, veřejné API) potřebuje ADR v `docs/adr/`
  ([jak na to](docs/adr/README.md)).

## Postup práce

1. Práce se plánuje v [issues](https://github.com/Luquas95/Samar/issues) podle
   [milníků](https://github.com/Luquas95/Samar/milestones) (fáze z [docs/ROADMAP.md](docs/ROADMAP.md)).
2. Pro každé issue vlastní větev: `issue-<číslo>-<krátký-popis>`, např. `issue-1-workspace`.
3. Commity v češtině, první řádek stručně v rozkazovacím způsobu („Přidej parser wikilinků“).
4. Pull request do `main` s `Closes #<číslo>` v popisu, s milníkem a štítky.
5. Nejdřív se píše kód celého kroku, sestavení, testy a CI se pouštějí až na konci (sestavení
   je pomalé). Před PR musí projít `fmt`, `clippy` i testy.
6. Bod v [ROADMAP](docs/ROADMAP.md) nebo v checklistu issue se odškrtává **až s důkazem** v PR:
   test, měření (číslo a postup v [PERFORMANCE.md](docs/PERFORMANCE.md)) nebo screenshot
   z okna. Co ověřené není (chybí zařízení, účet, skutečná data), zůstává neodškrtnuté, nebo se
   u bodu výslovně napíše, co ověřeno není.

Pojmy používej podle [glosáře](docs/GLOSSARY.md).

## Štítky

Typ práce (jednotná sada pro všechny repozitáře autora):

| Štítek | Kdy |
|---|---|
| `ToDo` | nová funkce k implementaci |
| `Plan` | návrh funkce ke konzultaci |
| `Bug` | chyba |
| `Documentation` | dokumentace |
| `Test` | k otestování uživatelem |
| `Question` | otázka, chybí informace |
| `Help wanted` | potřeba víc pozornosti |
| `Ignore` | nepracovat na tom |

Fáze: `fáze-0` až `fáze-11` odpovídají milníkům, `průběžně` označuje úkoly napříč fázemi.

## Testovací vault

`fixtures/vault/` obsahuje ukázky všech syntaxí, které Samar podporuje. Při přidání nové
syntaxe přidej i ukázku do fixtures a test, který ji ověřuje. Složka `.samar` testovacího vaultu
je v `.gitignore`, protože ji aplikace sama zapisuje; ukázková konfigurace s pravidly režimů je proto
v `fixtures/current-view-config.toml` (pro ruční test ji zkopíruj do `vault/.samar/config.toml`).

## Ruční test GUI (Wayland / Sway)

Změny vstupu (klávesnice, myš, schránka) se musí ověřit ve skutečném okně, testy `Action` nestačí.
Na Swayi to jde automatizovat:

```sh
S=$(mktemp -d); cp -r fixtures/vault $S/vault
XDG_CONFIG_HOME=$S/config cargo run --release -p samar-app -- $S/vault/README.md &   # oddělená konfigurace
```

| Co | Nástroj |
|---|---|
| psaní přes skutečné rozložení (včetně `cz` a mrtvých kláves) | `ydotool key <kód>:1 <kód>:0` + `swaymsg 'input type:keyboard xkb_switch_layout 1'` |
| psaní libovolného textu | `wtype "text"` |
| pozice ukazatele, klik | `swaymsg 'seat seat0 cursor set X Y'`, `… cursor press/release button1` |
| tažení myší | stisk přes `swaymsg`, pohyb přes `ydotool mousemove -x 5 -y 0` |
| schránka | `wl-copy`, `wl-paste` |
| kontrola pravopisu | `hunspell` + slovníky `cs_CZ`, `en_US` |
| klíčenka (hesla synchronizace) | `secret-tool` (libsecret) + `gnome-keyring-daemon` na izolované sběrnici |
| server pro synchronizaci | `docker run -p 127.0.0.1:8099:80 nextcloud` (WebDAV na `/remote.php/dav/files/<uživatel>/…`) |
| dialog pro uložení (portál) | `dbus-run-session` (izolovaná sběrnice, portál GTK se spustí sám) |
| screenshot okna | `grim -g "X,Y ŠxV"` (geometrie z `swaymsg -t get_tree`) |
| události, které aplikace opravdu dostala | `WAYLAND_DEBUG=1` |

Pasti:

- `seat … cursor set` bere souřadnice **relativně k výstupu**, ne ke globálnímu rozložení
  z `get_tree`. Od y okna odečti y výstupu (`swaymsg -t get_outputs`).
- Během drženého tlačítka `cursor set` neposílá `motion`, proto pohyb při tažení přes `ydotool`.
- `ydotool` jde přes `uinput`, takže zasáhne i skutečnou relaci, ne jen headless Sway. Na
  testovacím displeji pošli stisk, pohyb i uvolnění z jednoho klienta `zwlr_virtual_pointer_v1`
  (`motion_absolute` + `button`). Stisk přes `swaymsg` s pohybem z jiného zařízení Iced za
  tažení nepovažuje.
- `ydotool` potřebuje běžící `ydotoold` a člena skupiny `input`.
- Obsah editoru je nejspolehlivější ověřit přes Ctrl+A, Ctrl+C a `wl-paste`, nebo v souboru po autosave.
- `wtype` posílá s každým spuštěním novou mapu kláves a první klávesa se občas ztratí. Pomůže
  úvodní pauza: `wtype -s 300 -M ctrl -k equal -m ctrl`.
- Ctrl+kolečko (zoom textu): drž Ctrl přes `wtype -M ctrl -s 2500 -m ctrl &` a kolečko pošli přes
  ukazatel (`axis_discrete` v `zwlr_virtual_pointer_v1`).
- Kontrola pravopisu potřebuje `hunspell` a slovníky. S izolovaným `XDG_DATA_HOME` je Hunspell
  hledá v `$XDG_DATA_HOME/hunspell` (soubory `cs_CZ.aff`/`.dic`, `en_US.aff`/`.dic`).
- Aplikaci spouštěj v `dbus-run-session`. Jinak dialogy pro uložení (portál) i klíčenka jdou na
  skutečnou relaci uživatele. Klíčenku pro test odemkni na izolované sběrnici:
  `printf heslo | gnome-keyring-daemon --unlock --components=secrets --daemonize`, pak
  `exec samar`. Adresu sběrnice pro `secret-tool lookup` najdeš v `/proc/<PID>/environ`.
- Dialog pro uložení otevírá aktuální složku procesu. Kvůli screenshotům spouštěj aplikaci
  z neutrální složky (např. výstupní ve scratchpadu), ne z repozitáře.
- Neukončený `wl-copy` na testovacím displeji drží nabídku schránky. Klientská knihovna schránky
  na ní může skončit chybou protokolu (`not a valid new object id … data_offer`), proto ho po
  testu ukonči.
- Schránka i primární výběr (prostřední tlačítko) potřebují fokus klávesnice. Headless seat
  klávesnici nemá a `wtype` ji vytvoří jen na dobu svého běhu. Při testu primárního výběru proto
  nech na pozadí běžet `wtype -s 30000 &`.

### Kouřový test

`tools/gui-test/smoke.sh` otevře v headless Swayi postupně každou poznámku z kopie `fixtures/vault`
(aplikace dostane poznámku jako argument), uloží screenshot a ověří, že aplikace běží a v logu
není panic. HOME a XDG_* jsou v dočasné složce.

```sh
cargo build -p samar-app                     # nebo SAMAR_BIN=target/release/samar
eval "$(tools/gui-test/headless.sh)"
tools/gui-test/smoke.sh /tmp/smoke           # SMOKE_FILTER='^Mermaid' jen vybrané poznámky
```

Testy základních toků přes rozhraní (strom, editor, taby, dialogy, paleta, Nastavení) jsou
v `crates/samar-app/src/app/ui_flows.rs`: `iced_test::Simulator` kliká nad skutečným `view()`.

### Izolovaně v headless Swayi

Test ve vlastní instanci Swaye bez obrazovky nezasahuje do plochy uživatele (fokus, myš, klávesy)
a jde pouštět souběžně s jeho prací:

```sh
eval "$(tools/gui-test/headless.sh)"        # headless Sway 1600×1000 + virtuální ukazatel $VP
S=$(mktemp -d); cp -r fixtures/vault $S/vault
HOME=$S/home XDG_CONFIG_HOME=$S/config XDG_STATE_HOME=$S/state XDG_DATA_HOME=$S/data \
  XDG_CACHE_HOME=$S/cache target/debug/samar $S/vault/README.md &
$VP m 800 500 w 80 c          # pohyb a klik (souřadnice výstupu)
$VP m 800 500 w 80 r          # klik pravým tlačítkem
$VP m 800 500 w 80 s 4        # 4 kroky kolečka dolů (záporné nahoru)
$VP m 400 300 d m 500 350 u   # tažení
wtype -k Shift_L "text"       # psaní
grim shot.png                 # screenshot celého výstupu
swaymsg output HEADLESS-1 resolution 1100x800   # změna velikosti okna
export VP_W=1100 VP_H=800    # …a stejný rozměr pro vptr, jinak klik míří jinam
```

Pasti:

- Headless Sway nemá ukazovací zařízení, proto `swaymsg seat … cursor` ani `ydotool` nefungují
  (`ydotool` by navíc psal do skutečné session). Na ukazatel je `vptr`.
- `wtype` při každém spuštění připojí novou klávesnici a první klávesa se může ztratit. Proto
  začínat neškodnou klávesou (`-k Shift_L`). Zkratky s Ctrl přes `-M ctrl` nejsou spolehlivé,
  příkazy jdou přes tlačítko „Příkazy“ ve stavovém řádku.
- Tažení musí být v jednom volání `vptr` (`d … m … u`). Když proces skončí, Sway jeho zařízení
  zruší a stisknuté tlačítko pustí.
- Každé volání `vptr` připojí nový ukazatel a aplikace si ho naváže až za desítky milisekund.
  Stisk poslaný hned by se ztratil (ve `WAYLAND_DEBUG` je `button` dřív než `get_pointer`), proto
  začínat čekáním: `$VP w 300 m X Y c`.
- Přetažení souboru zvenku (#216): `tools/gui-test/dnd-source.py soubor.png &` otevře okno GTK,
  které soubor nabídne jako `text/uri-list` (`swaymsg '[app_id="test.dndzdroj"] floating enable,
  move position 1290 760'`). Tažení pak v jednom volání: `$VP w 300 m 1440 860 w 200 d w 150
  m 1420 850 w 80 … m 600 700 w 300 u` (několik kroků pohybu, ať GTK tažení rozpozná).
- Obrázek do schránky: `wl-copy --type image/png < obr.png`, pak v editoru Ctrl+V.
- Snímky za sekundu: spustit aplikaci s `WAYLAND_DEBUG=1`, táhnout s `VP_GAP=4` (vstup ~250 Hz,
  výchozí pauza 30 ms by snímky omezila na ~25/s) a spočítat řádky `wl_surface#….commit()` za dobu
  tažení. Měřit release build.
- `pkill -f <cesta k binárce>` zabije i shell, který příkaz spouští (cesta je v jeho příkazovém
  řádku), a `pkill -x samar` i nainstalovaný Samar uživatele. Aplikaci ukončovat podle PID
  (`$!` po spuštění na pozadí).
- Grafika se liší podle rendereru: `ICED_BACKEND=tiny-skia` pro porovnání s wgpu,
  `SAMAR_MSAA=0|1` přebije automatické vypnutí MSAA na Intel Gen7–8 (#154).

## Android

Dnešní verze pro Android je `samar-app` v Icedu v `GameActivity` a dostává jen opravy. Nová
aplikace v Kotlinu nad jádrem v Rustu ([ADR 0051](docs/adr/0051-android-kotlin-nad-jadrem-v-rustu.md))
je rozpracovaná ve větvi `issue-34-android-kotlin`; její sestavení popíše až její PR.

Sestavení APK pro `arm64-v8a` (Android 9+, [ADR 0041](docs/adr/0041-android-sestaveni.md)). Potřeba je:

- cíl Rustu: `rustup target add aarch64-linux-android`,
- Android SDK v `$ANDROID_HOME` (výchozí `~/Android/Sdk`) s `build-tools` a `platforms;android-35` nebo novější,
- Android NDK r23 nebo novější. Bez `ANDROID_NDK_HOME` se vezme nejnovější `$ANDROID_HOME/ndk/*`
  (`sdkmanager "ndk;28.2.13676358"`),
- JDK (`javac`, `jar`), `curl` a `unzip`: GameActivity a její Java knihovny AndroidX ([ADR 0042](docs/adr/0042-android-ime.md))
  se při prvním sestavení stáhnou podle `packaging/android/maven.lock` do `target/android-maven` (s kontrolou
  SHA-256) a převedou přes `d8` na `classes.dex`,
- `python3` (balení APK) a ladicí klíč `~/.android/debug.keystore`. Bez Android Studia ho vytvoří:
  `keytool -genkeypair -keystore ~/.android/debug.keystore -alias androiddebugkey -storepass android
  -keypass android -keyalg RSA -validity 10000 -dname "CN=Android Debug,O=Android,C=US"`.

```sh
packaging/android/android-cargo.sh clippy --lib -p samar-app -- -D warnings  # lint pro Android
packaging/android/build-apk.sh                     # target/android/samar.apk, podpis ladicím klíčem
packaging/android/build-apk.sh --debuggable        # laditelné APK (pro adb shell run-as)
adb install -r --user 0 target/android/samar.apk   # --user 0: jinak se instaluje i do pracovního profilu
```

`android-cargo.sh` nastaví překladač, linker a `ar` z NDK (API 28) a spustí `cargo` pro
`aarch64-linux-android`. Vazby QuickJS (`rquickjs-sys`) se pro Android generují při sestavení
přes `bindgen` s `libclang` z NDK, jiný `clang` není potřeba.

Sestavení bere až 5 GB RAM a na slabším stroji trvá přes půl hodiny. Android se v CI nesestavuje.

## Licence

Samar je dostupný pod licencí MIT nebo Apache-2.0, podle volby uživatele.
Příspěvky jsou přijímány pod stejnými podmínkami.
