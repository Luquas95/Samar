# Stav práce a předávka

Shrnutí rozpracované práce, aby na ni mohl navázat další vývojář nebo agent.
Aktuální ke **2026-12-11**, `main` = merge PR #150. Podrobnosti jsou vždy v issues a PR na GitHubu.

## Hotovo (zmergováno)

| PR | Co | Issues |
|---|---|---|
| #107 | Kratší sestavení na Archu: profil `dist` (thin LTO, 1 codegen unit), PKGBUILD s `!lto` a `!debug`. Na MacBooku s 8 GB RAM 1 h 10 min místo 3,5 h. | #106 (část) |
| #126 | Uvítací obrazovka při prvním spuštění: nový vault v `~/samar`, vault jinde, otevřít složku, ukázkový vault, vaulty z Obsidianu. | #105 |
| #128 | Android: start a návrat z pozadí (znovuvytvoření povrchu), uložení při ztrátě fokusu, dotyk dokončí tažení. | #113, #114, #116, #124 |
| #129 | Android: Enter a Tab ze softwarové klávesnice, zkratky s modifikátory, znovuvysunutí klávesnice klepnutím, klepnutí na odkaz v Live Preview, švihnutí a systémové Zpět zavře šuplík, dlouhý stisk otevře kontextové menu, tlačítko „Příkazy“ ve stavovém řádku. | #118, #119, #122, #123, #125 |
| #150 | `build-apk.sh` mimo autorův stroj: `packaging/android/android-cargo.sh` v repu, NDK z `$ANDROID_HOME/ndk`, vazby QuickJS přes `bindgen` s `libclang` z NDK, volba `--debuggable`, návod v `CONTRIBUTING.md`. | #127 |
| #148 | Android: odsazení obsahu od stavového řádku, lišty gest a klávesnice podle „content rect“ aktivity (`iced_winit::android_insets()`, `Mobile.insets`) a načtení písem z `/system/fonts`. | #115, #120, #121 |

### Ověření

- **Arch Linux:** sestavení `main` 29d92d7 (s uvítací obrazovkou) proběhlo a je nainstalované (2026-12-10). Uvítací obrazovka byla ručně otestovaná v okně: vytvoření vaultu, nedávné vaulty i ukázkový vault fungují. Issue #105 zatím zůstává otevřené k odškrtnutí.
- **Android:** opravy z #128, #129 a #148 prošly clippy pro `aarch64-linux-android` a testy, ale **na zařízení zatím ověřené nejsou**. Je potřeba zopakovat ruční testy #108–#112 na tabletu.

## Otevřené PR (čekají na ruční test v okně)

| PR | Co | Issues |
|---|---|---|
| #151 | Citlivé volby (`sync.*`, `jira.*`, `agent.command`, `agent.trust-vault-config`, `map.network`, `media-import.network`) jen z globální vrstvy (`Layers::global_value`, `modules::global_only`), Nastavení je zapisuje globálně; synchronizace tiká i v nečinnosti; radar otevírá správnou poznámku; nastavení grafu v otevřeném tabu; rozložení velkého grafu. CI zelené. | #136, #137, #139, #143, #144, #145, #138 (část) |
| #152 | Diagramy Mermaid po rolování (geometrie bez `canvas::Cache`), chybný flowchart zůstane kódem, export s jednou příponou, zalamování ve sloupcích (výška bloku podle šířky), odkazy v `columns`/`map`/`timeline` v indexu, značky mapy nad dlaždicemi (`Decor::Layer`), plátno, lišta kresby, Excalidraw, filmy z Wikidat. | #130–#135, #140–#142, #146 |

Ruční test v okně (Sway) zatím neproběhl: debug build `samar-app` na stroji se 7 GB RAM a zaplněným swapem zastavil systém kvůli paměti. Připravený postup:
`S=$(mktemp -d); cp -r fixtures/vault $S/vault; XDG_CONFIG_HOME=$S/config cargo run -p samar-app -- $S/vault/README.md`.
Ověřit hlavně: rolování `Mermaid.md` (#130), sloupce v `Další bloky.md` při zúžení okna (#133), mapu s dlaždicemi (#135), lištu kresby a klik do tvaru v `Kresby/Architektura.excalidraw.md` (#141, #142), dvojklik na kartu v `Plátno.canvas` (#140), graf s 1000 poznámkami (#138, snímky přes `WAYLAND_DEBUG=1`). Screenshoty patří do PR před mergem.

## Další kroky (v tomto pořadí)

Každý krok je samostatná větev a PR z aktuálního `origin/main`.

1. **Ruční test a merge #151 a #152** (viz výše).
2. **#117 IME na Androidu** (diakritika, návrhy, diktování, emoji). `NativeActivity` neumí plnohodnotný vstup, potřebuje přechod na `GameActivity`. Je to větší změna, předem sepsat plán nebo ADR.
3. **Android 15 a novější.** `targetSdk 35` vynutí edge-to-edge a „content rect“ pak pokryje celé okno. Odsazení z #148 tam nejspíš nebude fungovat. Řešení je buď `windowOptOutEdgeToEdgeEnforcement` v tématu, nebo `WindowInsets` přes JNI.
4. **Celé APK přes nový `build-apk.sh`** zatím neproběhlo (ověřen jen `android-cargo.sh check -p samar-script` s NDK 28.2). Sestavit a zopakovat ruční testy #108–#112 na tabletu.
5. **Černá obrazovka po vypnutí a zapnutí displeje** (hlášení uživatele). Zatím není jasné, jestli na tabletu, nebo na Archu. Po upřesnění založit issue.
6. **#106 sestavení na Archu.** Zbývá rozbor duplicitních závislostí (`cargo tree -d`) a `--remap-path-prefix` („Package contains reference to $srcdir“).
7. **Ukázkový vault** se otevírá na prázdné poznámce „Domů“. Zvážit výchozí `Základy.md`.
8. **#138 plynulost grafu:** po #151 se rozložení zastaví, ale při posunu se geometrie pořád tesseluje znovu. Změřit a případně držet geometrii v cache nezávisle na posunu.

## Praktické poznámky

- **Android build bez rustupu v systému:** izolovaný rustup s cílem `aarch64-linux-android` lze mít mimo `~/.rustup` (`RUSTUP_HOME`, `PATH` na jeho `cargo/bin`). Cargo z Archu cíl Android nemá.
- **CI je rychlejší než lokální build** (cache závislostí), clippy a testy pro PR běží tam.
- **Kontroly před commitem:**
  - desktop: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  - Android: `clippy --lib -p samar-app` pro cíl `aarch64-linux-android`. Po změně ve `vendor/iced_winit` trvá na slabším stroji přes půl hodiny.
- **`vendor/iced_winit`** je upravená kopie Iced (ADR 0041). Úpravy jsou označené komentářem `Samar` a většinou jsou za `cfg(target_os = "android")`.
- **Paměť:** na strojích s 8 GB RAM nespouštět dva buildy Rustu najednou. Jeden build (linker) vezme až 5 GB.
