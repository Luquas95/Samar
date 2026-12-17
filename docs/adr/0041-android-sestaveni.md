# 0041: Android: sestavení APK, úpravy závislostí a omezení

- Stav: Přijato (aktivitu `NativeActivity` a APK bez Java kódu nahradila GameActivity, [0042](0042-android-ime.md))
- Datum: 2026-11-28
- Navazuje na: [0039](0039-android-dotyk-a-kompaktni-rozlozeni.md)

## Kontext

ADR 0039 nechalo otevřené sestavení pro `aarch64-linux-android`. Překážkami byly `rquickjs-sys` bez vazeb pro
Android, `trash`, `rfd`, chybějící vstupní bod `android_main` a nemožnost předat winitu `AndroidApp` přes Iced.

## Rozhodnutí

- **Knihovna + binárka.** `samar-app` má `lib.rs` (`run()`) a `crate-type = ["lib", "cdylib"]`; `main.rs` jen volá
  `samar_app::run()`. Na Androidu načte `NativeActivity` knihovnu `libsamar_app.so` (`android.app.lib_name =
  samar_app`) a zavolá `android_main`. APK nemá žádný Java kód (`hasCode="false"`).
- **Iced a winit.** Iced 0.14 nepředává winitu `AndroidApp` a bez něj smyčka událostí na Androidu nevznikne.
  `vendor/iced_winit` je kopie `iced_winit` 0.14.1 (MIT) s malou změnou: `set_android_app` + `with_android_app`
  v `run`, funkce `android-native-activity` pro winit a náhrada rozšíření `modifier_supplement`, které winit na
  Androidu nemá, stejnou cestou jako u Wasm. Připojuje se přes `[patch.crates-io]`. Po vydání Icedu s podporou
  Androidu se kopie smaže.
- **Koš.** Crate `trash` na Androidu nejde přeložit, proto je závislost jen mimo Android a `Vault::trash` přesune
  soubor do `.samar/trash/` ve vaultu.
- **Dialogy.** `rfd` na Androidu nejde přeložit; `dialogs.rs` ho obaluje a na Androidu vrací `None`
  (výběr složky a souboru, export diagramu a import tedy na telefonu zatím nefungují).
- **QuickJS.** `rquickjs-sys` nemá přibalené vazby pro Android. `samar-script` pro `target_os = "android"`
  zapíná feature `bindgen` a vazby se vygenerují při sestavení z hlaviček QuickJS. `libclang` i sysroot dodá
  NDK, nastaví je `packaging/android/android-cargo.sh`. *(Změněno 2026-12-11, #127: původně se kopírovaly
  vazby `aarch64-unknown-linux-gnu` přes `--config patch.crates-io` skriptem mimo repozitář.)*
- **Data aplikace.** `android_main` nastaví `HOME` a `XDG_*` na `internal_data_path()` a vault na
  `<data>/vault` (s ukázkovou poznámkou). `Samar::new` bere `SAMAR_VAULT` jako výchozí vault, když není argument.
- **Sestavení.** `packaging/android/build-apk.sh`: release bez LTO (paměť), `aapt2 link`, nativní knihovna
  nekomprimovaná, `zipalign`, `apksigner`. Podpis ladicím klíčem `~/.android/debug.keystore` nebo `--key`, `--debuggable` pro laditelné APK.
  Překladač a linker z NDK (r23+, výchozí nejnovější v `$ANDROID_HOME/ndk`) nastaví `android-cargo.sh`.
  Cíl `minSdk 28`, `targetSdk 35`, jen `arm64-v8a`.

## Důsledky

- **Ověřeno:** všechny crates včetně `samar-app` se přeloží pro `aarch64-linux-android`, `libsamar_app.so` se
  sestaví a nalinkuje s NDK r27c, APK se zabalí, podepíše a projde `apksigner verify`; `aapt2 dump badging` ukazuje
  správný balíček, aktivitu a oprávnění.
- **Neověřeno (není zařízení ani emulátor):** že aplikace na telefonu nastartuje (Vulkan v `wgpu`, písma systému,
  klávesnice, dotyk). Patří do testovacího issue #83.
- **Omezení:** APK má 85 MB (jedna nekomprimovaná nativní knihovna s `wgpu`, QuickJS a SQLite); vault je jen
  v úložišti aplikace (bez SAF a bez dialogů výběru souboru); `agent` a spouštění programů na Androidu nedává smysl
  a zůstává vypnuté nastavením; kontextové menu a lišta nad klávesnicí chybí.
- **CI:** Android se v CI nesestavuje (potřebuje NDK a ~40 minut); kontrola je ruční přes `packaging/android/android-cargo.sh`.

## Doplněk (2026-12-17)

Spuštění na zařízení je mezitím ověřené: na tabletu (Android 13) i na telefonu, viz PR #175, #201 a #204
a screenshoty `screenshots/android-*.png` a `screenshots/tablet-*.png`. Kontextové menu a lišta nad
klávesnicí přibyly v #204. Omezení vaultu (jen úložiště aplikace, bez SAF) platí dál.

## Doplněk 2026-12-17: dnešní podoba sestavení

Text rozhodnutí popisuje původní stav s `NativeActivity` a APK bez Java kódu. Dnes platí:
manifest (`packaging/android/AndroidManifest.xml`) má `android:hasCode="true"` a aktivitu
`SamarActivity` odvozenou z `GameActivity`; Java knihovny AndroidX se stahují podle
`packaging/android/maven.lock` a převádějí na `classes.dex` ([ADR 0042](0042-android-ime.md)).
Sestavení bylo mezi PR #248 a #268 rozbité (`tempfile` jen pro desktop), CI Android dál nestaví.
Po vydání aplikace v Kotlinu ([ADR 0051](0051-android-kotlin-nad-jadrem-v-rustu.md)) tuto ADR nahradí.
