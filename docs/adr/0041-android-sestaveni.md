# 0041: Android: sestavení APK, úpravy závislostí a omezení

- Stav: Přijato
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
- **QuickJS.** `rquickjs-sys` nemá vazby pro Android a bez `libclang` je nejde vygenerovat. Rozhraní QuickJS na
  libc nezávisí, proto `~/Documents/CC/bin/android-cargo.sh` zkopíruje vazby `aarch64-unknown-linux-gnu` pod
  názvem pro Android do `target/android-patch` a připojí je přes `--config patch.crates-io`. Repozitář se
  nemění; `packaging/android/build-apk.sh` po sestavení vrátí `Cargo.lock`.
- **Data aplikace.** `android_main` nastaví `HOME` a `XDG_*` na `internal_data_path()` a vault na
  `<data>/vault` (s ukázkovou poznámkou). `Samar::new` bere `SAMAR_VAULT` jako výchozí vault, když není argument.
- **Sestavení.** `packaging/android/build-apk.sh`: release bez LTO (paměť), `aapt2 link`, nativní knihovna
  nekomprimovaná, `zipalign`, `apksigner`. Podpis ladicím klíčem `~/.android/debug.keystore` nebo `--key`.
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
- **CI:** Android se v CI nesestavuje (potřebuje NDK a ~40 minut); kontrola je ruční přes `android-cargo.sh`.
