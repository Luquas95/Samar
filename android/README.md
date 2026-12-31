# Samar pro Android

Nativní aplikace v Kotlinu (Jetpack Compose) nad jádrem v Rustu. Rozhraní je
v Kotlinu, veškerá logika (index, hledání, zvýraznění, úkoly, šablony, synchronizace,
vykreslení diagramů) je v Rustu v knihovně `libsamar_ffi.so` (crate `crates/samar-ffi`).
Kontrakt mezi Kotlinem a Rustem, rozdělení práce a stav jsou v interní dokumentaci mimo
tento repozitář.

> Stav: aplikace se sestavuje (`assembleDebug`, `testDebugUnitTest` a `lintDebug` projdou)
> a 2026-12-18 prošla ručním testem na telefonu s Androidem 15. V emulátoru se nezkoušela.

## Co aplikace umí

- **Vault**: výběr složky ve sdíleném úložišti (oprávnění „Přístup ke všem souborům“, do
  Androidu 10 starší oprávnění ke čtení a zápisu), naposledy otevřené vaulty, po startu se
  otevře poslední.
- **Plocha Domů**: stejné widgety, názvy, pořadí a výchozí rozložení jako na počítači
  (soubor `.samar/dashboards/home.toml`, rozložení čte a zapisuje jádro). Na tabletu
  (od 600 dp šířky) mřížka o 12 sloupcích, na telefonu dlaždice pod sebou v pořadí čtení.
  Režim úprav: přidat widget z nabídky s hledáním, odebrat, přesunout (dlouhý stisk a tažení
  nebo šipky), změnit velikost na tabletu (roh dlaždice nebo nabídka Další akce widgetu), vrátit výchozí.
  Widget Graf kreslí okolí zvolené (jinak naposledy otevřené) poznámky do hloubky 1–3, rozmístění
  počítá jádro (nejvýš 150 uzlů); klepnutí na uzel otevře poznámku. Widget vypnutého modulu
  nabídne „Zapnout modul“.
- **Strom souborů**: rozbalování, řazení, nová poznámka (se šablonou podle pravidel vaultu)
  a složka, přejmenování a přesun s přepisem odkazů, smazání do koše vaultu (nebo přímo, podle volby „Mazání“), otevření přílohy
  v jiné aplikaci.
- **Příchozí obsah**: soubor `.md` z jiné aplikace se otevře (mimo vault se zkopíruje),
  sdílený text se uloží jako nová poznámka nebo připojí k denní poznámce.
- **Editor** (zdrojový režim): zvýraznění syntaxe z jádra, automatické ukládání, hlídání
  změn z jiného programu (dialog Přepsat / Načíst znovu), lišta nad klávesnicí (tučné,
  kurzíva, odkaz, tag, úkol, nadpis, odsazení, tabulka), doplňování odkazů a tagů,
  zaškrtávání úkolů, otevírání odkazů (poznámka, web, příloha, založení neexistující
  poznámky), vlastnosti frontmatteru, hledání a nahrazení, náhledy obrázků, diagramy Mermaid
  a vzorce jako obrázky, vložení šablony.
- **Hledání**: rychlé přepínání (s naposledy otevřenými poznámkami), zpětné a odchozí
  odkazy; obrazovka Hledání má pod polem záložky Text (fulltext s historií) a Tagy (strom
  tagů, pole ho filtruje, s modulem Tagy vypnutým záložka chybí).
- **Úkoly a kalendář**: přednastavené pohledy a vlastní dotaz `tasks`, zaškrtávání v souboru,
  kalendář s denními, týdenními a měsíčními poznámkami (založení se šablonou a otázkami).
- **Nastavení**: stejné členění a názvy jako na počítači (Obecné, Vzhled, Plocha Domů, Editor,
  Soubory a odkazy, O aplikaci a oddíly modulů), hledání podle názvu, popisu i klíče volby,
  „Vrátit výchozí“ u změněné volby, přepínač tento vault / všechny vaulty, zapnutí modulů
  a živý náhled ukázkové poznámky u Vzhledu a Editoru. Na tabletu je navigace nastavení
  v levém panelu a náhled vpravo, na telefonu seznam oddílů a náhled jako sbalitelná karta.
  Volby, popisy a výchozí hodnoty dává jádro (`settingsSchema`, crate `samar-settings`); které
  z nich Android ukazuje, určuje `ui/settings/SettingsModel.kt` (`AndroidSettings`). Motiv
  a „Omezit animace“ se ukládají na zařízení.
- **Synchronizace WebDAV**: na pozadí (WorkManager) i ručně, šifrování, potvrzení prvního
  běhu a mazání, přenos nastavení vaultu (jde vypnout); hesla jsou zašifrovaná klíčem v Android Keystore, ne v `config.toml`.
- **Úkoly v kalendáři (CalDAV)**: oddíl na obrazovce Synchronizace pod připojením poznámek. Každý
  vault má vlastní připojení (adresa, uživatel, interval) a vlastní heslo v Android Keystore,
  oddělené od hesla WebDAV. „Najít kalendáře“ vypíše kalendáře pro úkoly v účtu, „Ověřit
  připojení“ nic neukládá. První synchronizace s kalendářem ukáže plán a proběhne až po
  potvrzení; mazání a rušení úkolů, které čeká na potvrzení, se ptá jen po ručním běhu nebo po
  klepnutí na stav. Na pozadí (WorkManager) se úkoly synchronizují až po potvrzené první
  synchronizaci a běh na pozadí nikdy nic nepotvrzuje. Synchronizace souborů a úkolů neběží
  současně: druhý běh počká. „Odpojit“ smaže připojení i heslo kalendáře, stavový soubor ve
  vaultu zůstane.

## Co je záměrně vynecháno (ADR 0051)

- Live Preview (skrývání syntaxe na místě); editor je jen zdrojový režim se zvýrazněním.
- Plátno, kresby Excalidraw a draw.io, graf, radar.
- Čtečka PDF a EPUB (soubory se otevírají v jiné aplikaci).
- Skripty `samar-js` a rozšíření Wasm, AI agent, Jira.
- Úložiště přes SAF (`content://` stromy): první verze používá přímé cesty
  s `MANAGE_EXTERNAL_STORAGE`, proto se aplikace instaluje z APK, ne z Google Play.

Bloky, které mobil neumí, zůstanou vidět jako kód. Šablony se skripty `{{js: … }}` fungují
(QuickJS je v knihovně jádra, feature `js` crate `samar-ffi`).

## Sestavení

Potřeba:

- **JDK 17** (`JAVA_HOME`). Gradle wrapper (Gradle 9.9) je v repozitáři (`./gradlew`).
- **Android SDK** (`ANDROID_HOME` nebo `sdk.dir` v `local.properties`) s platformou
  **android-37.1** (`compileSdk` 37.1, vyžadují ho AndroidX navigation 2.10 a Compose foundation
  1.13; `targetSdk` zůstává 36) a **NDK** (ověřeno s r28c; `ANDROID_NDK_HOME`, jinak `ndk/`
  v SDK).
- **Rust** podle `rust-toolchain.toml` (stable) s cílem pro Android a **cargo-ndk** (ověřeno 4.1):

```sh
rustup target add aarch64-linux-android        # telefony a tablety (výchozí)
rustup target add x86_64-linux-android         # jen pro emulátor
cargo install cargo-ndk --locked
```

`cargo` s cargo-ndk musí být v `PATH` procesu Gradle (úloha `cargoNdk` volá `cargo ndk`).

Sestavení ladicí verze (v adresáři `android/`):

```sh
./gradlew --no-daemon assembleDebug
```

Před překladem Kotlinu spustí úloha `cargoNdk` (závislost `preBuild`) v kořeni repozitáře:

```sh
cargo ndk -t arm64-v8a --platform 26 -o android/app/src/main/jniLibs build --release -p samar-ffi
```

Stejný příkaz jde pustit i ručně a pak sestavit s `-Psamar.skipCargo=true`. První sestavení
jádra pro Android trvá na slabším stroji kolem 20 minut, další jen kontrolu. Volby:

- `-Psamar.abis=arm64-v8a,x86_64`: architektury jádra (výchozí jen `arm64-v8a`);
- `-Psamar.skipCargo=true`: přeskočit sestavení Rustu, když už knihovny v
  `app/src/main/jniLibs/` jsou (nebo při práci jen na Kotlinu; bez knihovny aplikace nespadne,
  volání jádra ohlásí „Knihovna jádra chybí“).

Výsledek: `app/build/outputs/apk/debug/app-debug.apk` (kolem 70 MB; knihovna jádra
`lib/arm64-v8a/libsamar_ffi.so` má i po odstranění symbolů kolem 54 MB, hlavně kvůli sazbě
matematiky a písmům). Balíček je `io.github.luquas95.samar` (stejný jako dosavadní verze
v GameActivity), verze 0.1.0.

Výkonnostní verze pro měření rychlosti (neladicí, profilovatelná, podepsaná ladicím klíčem,
takže jde nainstalovat přes ladicí verzi se zachováním dat; jádro v Rustu je stejné jako
u ladicí verze, `--release`):

```sh
./gradlew --no-daemon assemblePerf
```

Výsledek: `app/build/outputs/apk/perf/app-perf.apk`. Ladicí verze je kvůli ladění v ART
a Compose výrazně pomalejší, čísla o plynulosti (`dumpsys gfxinfo`) proto měřit na téhle.
Protože není ladicí, nefunguje u ní `adb shell run-as`.

Na stroji s málo pamětí (8 GB) nepouštět sestavení Rustu a Gradle současně. Limity Gradle
a Kotlin daemonu jsou v `gradle.properties`, sestavení Rustu omezí `CARGO_BUILD_JOBS=2`.

Kontrola, že knihovna exportuje všechny nativní metody `SamarCore`:

```sh
unzip -o app/build/outputs/apk/debug/app-debug.apk 'lib/*' -d build/apk-lib
$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-nm -D --defined-only \
    build/apk-lib/lib/arm64-v8a/libsamar_ffi.so | grep -c ' T Java_io_github_luquas95_samar_core_SamarCore_'
```

Číslo musí odpovídat počtu `external fun` v `core/SamarCore.kt` (teď 69).

## Testy

```sh
./gradlew testDebugUnitTest -Psamar.skipCargo=true   # testy Kotlinu na JVM (bez zařízení)
./gradlew lintDebug -Psamar.skipCargo=true           # Android lint
cargo test -p samar-ffi                              # testy jádra pro Android (v kořeni repozitáře)
```

Testy Kotlinu jsou v `app/src/test/` po balících (`ui/vault`, `ui/home`, `ui/editor`,
`ui/search`, `ui/tasks`, `ui/settings`, `sync`). Testují čistou logiku a ViewModely s falešnými
implementacemi jádra, knihovnu Rustu nepotřebují. Změny rozhraní je navíc potřeba ověřit na
skutečném zařízení.

## Struktura

| Cesta | Obsah |
|---|---|
| `app/src/main/java/…/core/` | obálky jádra: `SamarCore` (JNI), `VaultRepository`, `CoreTools`, modely JSON |
| `…/ui/vault/` | výběr vaultu, oprávnění, strom souborů, příchozí intenty |
| `…/ui/home/` | plocha Domů s widgety (mřížka, dlaždice pod sebou, režim úprav) |
| `…/ui/editor/` | editor poznámky |
| `…/ui/search/` | rychlé přepínání, hledání, odkazy, tagy |
| `…/ui/tasks/` | úkoly, kalendář, vložení šablony |
| `…/ui/settings/`, `…/ui/render/`, `…/sync/` | nastavení, synchronizace, vykreslení diagramů |
| `…/ui/common/`, `…/ui/navigation/`, `…/ui/theme/` | sdílené pomocníky, cíle navigace, téma |
