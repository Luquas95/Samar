# Samar pro Android

Nativní aplikace v Kotlinu (Jetpack Compose) nad jádrem v Rustu (ADR 0051). Rozhraní je
v Kotlinu, veškerá logika (index, hledání, zvýraznění, úkoly, šablony, synchronizace,
vykreslení diagramů) je v Rustu v knihovně `libsamar_ffi.so` (crate `crates/samar-ffi`).
Kontrakt mezi Kotlinem a Rustem je v [`FFI.md`](FFI.md), rozdělení práce a stav v
[`PLAN.md`](PLAN.md).

> Stav: kód je napsaný, ale **zatím se nesestavoval ani nezkoušel na zařízení**. Návod níže
> popisuje zamýšlený postup.

## Co aplikace umí

- **Vault**: výběr složky ve sdíleném úložišti (oprávnění „Přístup ke všem souborům“, do
  Androidu 10 starší oprávnění ke čtení a zápisu), naposledy otevřené vaulty, po startu se
  otevře poslední.
- **Strom souborů**: rozbalování, řazení, nová poznámka (se šablonou podle pravidel vaultu)
  a složka, přejmenování a přesun s přepisem odkazů, smazání do koše vaultu, otevření přílohy
  v jiné aplikaci.
- **Příchozí obsah**: soubor `.md` z jiné aplikace se otevře (mimo vault se zkopíruje),
  sdílený text se uloží jako nová poznámka nebo připojí k denní poznámce.
- **Editor** (zdrojový režim): zvýraznění syntaxe z jádra, automatické ukládání, hlídání
  změn z jiného programu (dialog Přepsat / Načíst znovu), lišta nad klávesnicí (tučné,
  kurzíva, odkaz, tag, úkol, nadpis, odsazení, tabulka), doplňování odkazů a tagů,
  zaškrtávání úkolů, otevírání odkazů (poznámka, web, příloha, založení neexistující
  poznámky), vlastnosti frontmatteru, hledání a nahrazení, náhledy obrázků, diagramy Mermaid
  a vzorce jako obrázky, vložení šablony.
- **Hledání**: rychlé přepínání (s naposledy otevřenými poznámkami), fulltext, zpětné
  a odchozí odkazy, strom tagů.
- **Úkoly a kalendář**: přednastavené pohledy a vlastní dotaz `tasks`, zaškrtávání v souboru,
  kalendář s denními, týdenními a měsíčními poznámkami (založení se šablonou a otázkami).
- **Nastavení**: téma (AMOLED / světlé / podle systému), volby úkolů, denních poznámek
  a šablon; zápis do nastavení vaultu nebo globálního nastavení aplikace.
- **Synchronizace WebDAV**: na pozadí (WorkManager) i ručně, šifrování, potvrzení prvního
  běhu a mazání; hesla jsou zašifrovaná klíčem v Android Keystore, ne v `config.toml`.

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

- JDK 17 nebo novější, Android SDK (platforma 36) a NDK (proměnná `ANDROID_NDK_HOME` nebo
  `ndk/` v Android SDK, cesta k SDK v `local.properties` nebo `ANDROID_HOME`);
- Rust s cíli pro Android a `cargo-ndk`:

```sh
rustup target add aarch64-linux-android        # telefony a tablety (výchozí)
rustup target add x86_64-linux-android         # jen pro emulátor
cargo install cargo-ndk
```

Sestavení ladicí verze (v adresáři `android/`):

```sh
./gradlew assembleDebug
```

Před překladem Kotlinu spustí úloha `cargoNdk` příkaz
`cargo ndk -t arm64-v8a --platform 26 -o app/src/main/jniLibs build --release -p samar-ffi`
v kořeni repozitáře. Volby:

- `-Psamar.abis=arm64-v8a,x86_64`: architektury jádra (výchozí jen `arm64-v8a`);
- `-Psamar.skipCargo=true`: přeskočit sestavení Rustu, když už knihovny v
  `app/src/main/jniLibs/` jsou (nebo při práci jen na Kotlinu; bez knihovny aplikace nespadne,
  volání jádra ohlásí „Knihovna jádra chybí“).

Výsledek: `app/build/outputs/apk/debug/app-debug.apk`. Balíček je
`io.github.luquas95.samar` (stejný jako dosavadní verze v GameActivity), verze 0.1.0.

## Testy

```sh
./gradlew testDebugUnitTest -Psamar.skipCargo=true   # testy Kotlinu na JVM (bez zařízení)
cargo test -p samar-ffi                              # testy jádra pro Android (v kořeni repozitáře)
```

Testy Kotlinu jsou v `app/src/test/` po balících (`ui/vault`, `ui/editor`, `ui/search`,
`ui/tasks`, `ui/settings`, `sync`). Testují čistou logiku a ViewModely s falešnými
implementacemi jádra, knihovnu Rustu nepotřebují. Změny rozhraní je navíc potřeba ověřit na
skutečném zařízení.

## Struktura

| Cesta | Obsah |
|---|---|
| `app/src/main/java/…/core/` | obálky jádra: `SamarCore` (JNI), `VaultRepository`, `CoreTools`, modely JSON |
| `…/ui/vault/` | výběr vaultu, oprávnění, strom souborů, příchozí intenty |
| `…/ui/editor/` | editor poznámky |
| `…/ui/search/` | rychlé přepínání, hledání, odkazy, tagy |
| `…/ui/tasks/` | úkoly, kalendář, vložení šablony |
| `…/ui/settings/`, `…/ui/render/`, `…/sync/` | nastavení, synchronizace, vykreslení diagramů |
| `…/ui/common/`, `…/ui/navigation/`, `…/ui/theme/` | sdílené pomocníky, cíle navigace, téma |
