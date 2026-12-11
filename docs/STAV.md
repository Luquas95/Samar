# Stav práce a předávka

Shrnutí rozpracované práce, aby na ni mohl navázat další vývojář nebo agent.
Aktuální ke **2026-12-11**, `main` = merge PR #148. Podrobnosti jsou vždy v issues a PR na GitHubu.

## Hotovo (zmergováno)

| PR | Co | Issues |
|---|---|---|
| #107 | Kratší sestavení na Archu: profil `dist` (thin LTO, 1 codegen unit), PKGBUILD s `!lto` a `!debug`. Na MacBooku s 8 GB RAM 1 h 10 min místo 3,5 h. | #106 (část) |
| #126 | Uvítací obrazovka při prvním spuštění: nový vault v `~/samar`, vault jinde, otevřít složku, ukázkový vault, vaulty z Obsidianu. | #105 |
| #128 | Android: start a návrat z pozadí (znovuvytvoření povrchu), uložení při ztrátě fokusu, dotyk dokončí tažení. | #113, #114, #116, #124 |
| #129 | Android: Enter a Tab ze softwarové klávesnice, zkratky s modifikátory, znovuvysunutí klávesnice klepnutím, klepnutí na odkaz v Live Preview, švihnutí a systémové Zpět zavře šuplík, dlouhý stisk otevře kontextové menu, tlačítko „Příkazy“ ve stavovém řádku. | #118, #119, #122, #123, #125 |
| #148 | Android: odsazení obsahu od stavového řádku, lišty gest a klávesnice podle „content rect“ aktivity (`iced_winit::android_insets()`, `Mobile.insets`) a načtení písem z `/system/fonts`. | #115, #120, #121 |

### Ověření

- **Arch Linux:** sestavení `main` 29d92d7 (s uvítací obrazovkou) proběhlo a je nainstalované (2026-12-10). Uvítací obrazovka byla ručně otestovaná v okně: vytvoření vaultu, nedávné vaulty i ukázkový vault fungují. Issue #105 zatím zůstává otevřené k odškrtnutí.
- **Android:** opravy z #128, #129 a #148 prošly clippy pro `aarch64-linux-android` a testy, ale **na zařízení zatím ověřené nejsou**. Je potřeba zopakovat ruční testy #108–#112 na tabletu.

## Další kroky (v tomto pořadí)

Každý krok je samostatná větev a PR z aktuálního `origin/main`. Merguje uživatel.

1. **#127 `build-apk.sh`.** Skript musí jít spustit mimo autorův stroj:
   - přesunout pomocný skript `android-cargo.sh` do repozitáře,
   - vyřešit vazby `rquickjs-sys` pro Android,
   - cestu k NDK brát z proměnné, ne pevně r27c.
2. **#117 IME na Androidu** (diakritika, návrhy, diktování, emoji). `NativeActivity` neumí plnohodnotný vstup, potřebuje přechod na `GameActivity`. Je to větší změna, předem sepsat plán nebo ADR.
3. **Android 15 a novější.** `targetSdk 35` vynutí edge-to-edge a „content rect“ pak pokryje celé okno. Odsazení z #148 tam nejspíš nebude fungovat. Řešení je buď `windowOptOutEdgeToEdgeEnforcement` v tématu, nebo `WindowInsets` přes JNI.
4. **Černá obrazovka po vypnutí a zapnutí displeje** (hlášení uživatele). Zatím není jasné, jestli na tabletu, nebo na Archu. Po upřesnění založit issue. Pokud jde o tablet a chyba trvá i po #128, je to návaznost na #113.
5. **#106 sestavení na Archu.** Zbývá:
   - rozbor duplicitních závislostí (`cargo tree -d`) a měření „před“,
   - zvážit `--remap-path-prefix`, protože makepkg hlásí „Package contains reference to $srcdir“.
6. **Ukázkový vault** se otevírá na prázdné poznámce „Domů“. Zvážit, jestli by výchozí poznámkou neměla být spíš `Základy.md`.
7. **Nové chyby #130–#147** (fáze 6–11) zatím nikdo neřešil.

## Praktické poznámky

- **Kontroly před commitem:**
  - desktop: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  - Android: `clippy --lib -p samar-app` pro cíl `aarch64-linux-android`. Po změně ve `vendor/iced_winit` trvá na slabším stroji přes půl hodiny.
- **`vendor/iced_winit`** je upravená kopie Iced (ADR 0041). Úpravy jsou označené komentářem `Samar` a většinou jsou za `cfg(target_os = "android")`.
- **Paměť:** na strojích s 8 GB RAM nespouštět dva buildy Rustu najednou. Jeden build (linker) vezme až 5 GB.
