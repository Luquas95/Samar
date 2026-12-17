# Stav práce a předávka

Shrnutí rozpracované práce, aby na ni mohl navázat další vývojář nebo agent.
Aktuální ke **2026-12-17**, `main` = merge PR #259. Podrobnosti jsou vždy v issues a PR na GitHubu.

## Teď: milník Revize

Probíhá milník [Revize](https://github.com/Luquas95/Samar/milestone/13) (#205–#232): revize celé
aplikace po prvním skutečném používání. Issues se zpracovávají po pořadí, každé ve vlastní větvi a PR.

- **Hotovo:** #205–#225, #227–#230, #235 krok 1 (zmergováno). Navíc #258: opakované otevření indexu při zamčené
  databázi (občasné selhání CI na `main`).
- **Čeká na rozhodnutí autora:**
  - #226 (Dataview a Templater): spočítáno, co vault používá, návrh v komentáři, ADR po rozhodnutí;
  - #227 (linter): bod s novými pravidly, autorovo nastavení Linteru nemá zapnutá žádná.
  - #232: návrh ADR 0051 (Android v Kotlinu nad Rustem) v PR #260, nemergovat. Otevřené otázky:
    licence UniFFI (MPL-2.0) nebo `jni`, cesta k SAF a rozsah mobilní verze;
  - #235 krok 2 (vlastní sazba pro jednu tabulku nebo blok kódu, posun po blocích) jen podle potřeby;
    krok 1 (volba „Zalamování řádků“ a vodorovné rolování celého editoru) je hotový.
- **Na autorovi:** #231, týdenní test nad kopií vaultu. Postup je v komentáři issue, binárka
  `target/release/samar` je sestavená z `main`.
- **K prověření:**
  - `editor_view/remote.rs`: se zapnutou globální volbou `images.network` stahuje obrázky z libovolné
    adresy v poznámce, i z místní sítě a `localhost` (cizí vault tak může vyvolat požadavky do LAN).
    Nalezeno při bezpečnostní kontrole #225, není to změna z milníku;
  - testovací kontejner `samar-nc-test` (Nextcloud) zůstal v Dockeru ve stavu „Stopping“.
- **CI** na GitHubu znovu běží; každý PR se slučuje až po zeleném CI na posledním commitu.
- **Aktualizace verzí** závislostí jsou dál pozastavené (#199) a verze aplikace se nemění.

## Starší historie (před milníkem Revize)

| PR | Co | Issues |
|---|---|---|
| #107 | Kratší sestavení na Archu: profil `dist` (thin LTO, 1 codegen unit), PKGBUILD s `!lto` a `!debug`. Na MacBooku s 8 GB RAM 1 h 10 min místo 3,5 h. | #106 (část) |
| #126 | Uvítací obrazovka při prvním spuštění: nový vault v `~/samar`, vault jinde, otevřít složku, ukázkový vault, vaulty z Obsidianu. | #105 |
| #128 | Android: start a návrat z pozadí (znovuvytvoření povrchu), uložení při ztrátě fokusu, dotyk dokončí tažení. | #113, #114, #116, #124 |
| #129 | Android: Enter a Tab ze softwarové klávesnice, zkratky s modifikátory, znovuvysunutí klávesnice klepnutím, klepnutí na odkaz v Live Preview, švihnutí a systémové Zpět zavře šuplík, dlouhý stisk otevře kontextové menu, tlačítko „Příkazy“ ve stavovém řádku. | #118, #119, #122, #123, #125 |
| #150 | `build-apk.sh` mimo autorův stroj: `packaging/android/android-cargo.sh` v repu, NDK z `$ANDROID_HOME/ndk`, vazby QuickJS přes `bindgen` s `libclang` z NDK, volba `--debuggable`, návod v `CONTRIBUTING.md`. | #127 |
| #151 | Citlivé volby (`sync.*`, `jira.*`, `agent.command`, `agent.trust-vault-config`, `map.network`, `media-import.network`) jen z globální vrstvy, Nastavení je zapisuje globálně. Synchronizace tiká i v nečinnosti, radar otevírá správnou poznámku, nastavení grafu se projeví v otevřeném tabu, velký graf se rozprostře a zastaví. | #136, #137, #139, #143, #144, #145, #138 (část) |
| #152 | Diagramy Mermaid po rolování a ve vlastních vrstvách, chybný flowchart zůstane kódem, export s jednou příponou, zalamování ve sloupcích, odkazy v `columns`/`map`/`timeline` v indexu, značky mapy nad dlaždicemi, plátno, lišta kresby, Excalidraw, filmy z Wikidat. | #130–#135, #140–#142, #146 |
| #148 | Android: odsazení obsahu od stavového řádku, lišty gest a klávesnice podle „content rect“ aktivity (`iced_winit::android_insets()`, `Mobile.insets`) a načtení písem z `/system/fonts`. | #115, #120, #121 |

### Ověření

- **Arch Linux:** sestavení `main` 29d92d7 (s uvítací obrazovkou) proběhlo a je nainstalované (2026-12-10). Uvítací obrazovka byla ručně otestovaná v okně: vytvoření vaultu, nedávné vaulty i ukázkový vault fungují. Issue #105 je po ručním testu v headless Swayi (#166) uzavřené.
- **Android:** opravy z #128, #129 a #148 prošly clippy pro `aarch64-linux-android` a testy, ale **na zařízení zatím ověřené nejsou**. Je potřeba zopakovat ruční testy #108–#112 na tabletu.

## Hotovo v této session (vše zmergované)

| PR | Co | Issues |
|---|---|---|
| #155 | MSAA vypnuté na grafikách Intel Gen7–8 (Mesa hasvk), `SAMAR_MSAA=0\|1` volbu přebije | #154 |
| #156 | Ruční test GUI v headless Swayi (`tools/gui-test/`) | |
| #157 | Ukázkový vault začíná na README | #105 |
| #158 | `resvg` sjednocený s typst (−6 crates), `--remap-path-prefix` v PKGBUILD, rozbor `cargo tree -d` v issue | #106 |
| #159 | Šipky Excalidraw jdou s taženým tvarem (`startBinding`/`endBinding`) | #142 |
| #162 | Opt-out vynuceného edge-to-edge na Androidu 15 (téma `Samar`, `values-v35`), neověřeno na zařízení | #115 |
| #160 | Texty bloků `columns`/`timeline`/`statblock` se měří (dřív odhad, mezera před odkazem) | #133 |
| #163 | Graf: posun bez nové tesselace (`Shifted`), kamera sleduje rozložení (konec klubka), CPU na snímek 10,3 → 4,6 ms | #138 |
| #164 | Předávka, úskalí ručního testu GUI, `VP_GAP` ve `vptr` | |
| #165 | Šipky a text Excalidraw drží u tvaru i při změně velikosti | #142 |
| #166 | Screenshoty z ručního testu uvítací obrazovky | #105 |
| #167 | Zalamování textu uvnitř tvaru v kresbě (tvar se zvýší, po změně velikosti přezalomí) | #142 |
| #168 | Předávka po #163–#167 | |
| #169 | Logo kapky nad vlnkami místo ikony „S“: okno, `hicolor` v PKGBUILD, AppImage, adaptivní ikona Androidu, README | #147 |
| #170 | Předávka po #167–#169 | |
| #161 | ADR 0042 přijato: IME na Androidu přes GameActivity a úpravu winitu (varianta 1) | #117 |
| #172 | Předávka po #161 a #171 | |
| #173 | `build-apk.sh` respektuje `CARGO_TARGET_DIR` (knihovna, výstup, mezipaměť Maven) | #127 |
| #175 | Android po testu na tabletu: IME skládá a nabízí návrhy (buffer se nemaže po commitu, úbytek jde jako Backspace), `SamarActivity` (obsah mezi lištami, šipky Gboardu do aplikace), vynechání COLRv1 emoji písma | #117 |
| #176 | Hledání filmů (Wikidata): časový limit 45 s místo 15 s | #83 |
| #177 | Paleta: příkaz modulu se řadí před „Modul: zapnout/vypnout …“ | |
| #180 | Rizika z kontroly repozitáře: akce CI připnuté na SHA, `rusqlite` 0.44 (RUSTSEC-2026-0459), `serde_json` v `samar-slova`, `.env` v `.gitignore`, `.pre-commit-config.yaml` (gitleaks, fmt), licence závislostí v ADR 0008 | |
| #181 | Editor zachytává jen prst, který začal v jeho ploše: tlačítko „Příkazy“ ve stavovém řádku reaguje i s otevřenou poznámkou. **Neověřeno na zařízení.** | #179 |
| #182 | Předávka po #180 a #181 | |
| #183–#186 | Dependabot: skupina minor/patch, `rfd` 0.18, `base64` 0.23, `notify` 9 | |
| #188 | `resvg` ve verzi typst-render (komentář v `samar-render`) a pravidlo v Dependabotu proti minor/major aktualizacím | #158 |
| #189 | Workflow AppImage (`.github/workflows/appimage.yml`): sestavení na Ubuntu 22.04 (glibc 2.35), kontrola nejvyšší verze GLIBC, `.desktop` a ikony, artefakt; ověřeno spuštěním v headless Swayi na Archu | #36 |
| #193 | Animované logo na úvodní obrazovce (iced canvas: kapka dopadne, rozběhnou se vlnky, ~1,6 s, pak statické) | #147 (část) |
| #194 | Předávka po #182–#193 | |
| #195 | `chacha20poly1305` 0.11 v `samar-sync` (místo Dependabot #191); formát `SAMARENC1` beze změny, test dešifruje soubor ze 0.10. **Zmergováno bez CI** (viz níže), lokálně testy a clippy `samar-sync`. | |
| #196 | `tiny-skia` drží verzi iced (místo #190), pravidlo v Dependabotu. Bez CI, jen konfigurace. | |
| #199 | **Aktualizace verzí závislostí pozastavené** (pokyn autora 2026-12-15): `open-pull-requests-limit: 0` u všech ekosystémů; Dependabot PR #192, #197, #198 zavřené. Neposouvat verze, dokud to autor nezruší. | |
| #171 | IME na Androidu: GameActivity, `vendor/winit` (`Ime::Commit`/`Preedit`), AndroidX z `maven.lock` jako `classes.dex`, okraje relativně k povrchu, Enter/Tab z IME jako klávesy, hesla bez učení klávesnice. **Neověřeno na zařízení.** | #117 (otevřené) |

## Otevřené PR

| PR | Co | Stav |
|---|---|---|
| – | žádné | |

## Upozornění

- **GitHub Actions** mezi 2026-12-14 a obnovením neběžely (platba účtu); od té doby CI běží. PR #195 a #196 jsou zmergované bez CI.

## Další kroky (v tomto pořadí)

Každý krok je samostatná větev a PR z aktuálního `origin/main`.

1. **Ověřit #181 na tabletu** (#179): s otevřenou poznámkou klepnout na „Příkazy“ → otevře se paleta. Gesta v editoru (klepnutí, rolování, výběr, švih) musí fungovat dál. Příčina byla v `EditorWidget::touch_gestures`: editor zachytával i `FingerLifted` mimo svou plochu, a tlačítko za ním ve stromu prvků pak zprávu neodeslalo.
   **Na tabletu je nainstalované dočasné laditelné APK s logem zpráv**: před dalším použitím nainstalovat normální build (`packaging/android/build-apk.sh`, `adb install -r --user 0 …`).
2. **Zbývající ruční testy Androidu na tabletu** (Lenovo TB-Q706F, Android 13). Ověřeno 2026-12-12:
   - IME (#117, viz #175): návrhy, diakritika, Backspace, Enter/Tab, emoji, šipky, odsazení. Neověřeno: diktování, pole pro heslo.
   - Text se uloží po přepnutí do jiné aplikace i po zavření z přehledu a studeném startu (#108, #112).
   - Zbývá: #108 zámek obrazovky, #110 wikilink, šipka nadpisu, druhý prst, #111 velikost lišty a švihy na telefonu, #112 nová poznámka, mazání do `.samar/trash`, přejmenování a přesun, nastavení po restartu. Ověřit #162.
   **Pravidlo pro tablet uživatele (2026-12-12):** sahat jen na Samar. Neotevírat jiné aplikace (ani systémové Nastavení), nepoužívat přehled aplikací („Vymazat vše“, švihání karet), nezamykat displej tlačítkem napájení a neměnit nastavení systému ani klávesnice. Testy, které to vyžadují (přepnutí do jiné aplikace, zamčení, zavření z přehledu), udělá uživatel nebo je předem výslovně schválí.
3. **IME na desktopu (#34):** test s fcitx5 v headless Swayi nic nerozhodl, `wtype` mění klávesnice a text-input se nezapne. Ověřit ve skutečném sezení, postup v komentáři v #34.
   **Follow-up #117:** IME nevidí text editoru před místem, kde psaní začalo (buffer se maže při klepnutí do editoru), takže velké písmeno na začátku věty pozná jen v rámci nově psaného textu. Řešení = posílat okolní text editoru do stavu IME.
4. **Černá obrazovka po vypnutí a zapnutí displeje** (hlášení uživatele). Zatím není jasné, jestli na tabletu, nebo na Archu. Na Archu zkusit s #155. Po upřesnění založit issue.
5. **#147:** zbývá ruční kontrola ikony okna a ve spouštěči na ploše s nainstalovaným balíčkem (světlé i tmavé pozadí). Headless Sway ikonu nezobrazuje.
6. **#83 zbývající ruční testy:** ověřeno 2026-12-12 `agent.command`, `sync.interval`, šifrování a `allow-http` (lokální WebDAV), import filmů (po #176). Zbývá na uživateli: plynulost grafu 60 fps ve skutečném okně, zpětné otevření kresby v Obsidianu, Jira s účtem, synchronizace na skutečný Nextcloud a přes Tailscale.
7. **Zbytek z kontroly repozitáře** (po #180): zranitelné nepřímé závislosti bez kompatibilní opravy (`lru` 0.16 z iced/cryoglyph, `quick-xml` 0.38 z typst/citationberg, `rkyv` 0.7 z mitex) čekají na nové verze iced, typst a mitex. Neudržované crates jsou jen informativní hlášení; `unsafe-libyaml` zůstane přes typst (`hayagriva` → `serde_yaml`), i kdybychom vyměnili `serde_yaml_ng`. Ochrana větve `main` je nastavení GitHubu, rozhodne autor. `new Function` v `prelude.js` je záměr (vzorce vlastností).
8. **#106 uzavřené, AppImage z #36 hotové:** dnešní profil `release` je proti stavu před #107 o 14 % rychlejší (20,5 proti 24 min) a potřebuje o třetinu méně paměti, podrobnosti v #106. AppImage staví workflow z #189.

## Praktické poznámky

- **Android build bez rustupu v systému:** izolovaný rustup s cílem `aarch64-linux-android` je v `target/android-rustup` (`RUSTUP_HOME=target/android-rustup/rustup`, `PATH` na `target/android-rustup/cargo/bin`). Repo má `rust-toolchain.toml` na `stable`, cíl se proto přidává k `stable`. Cargo z Archu cíl Android nemá. První `clippy` pro Android trvá asi 30 minut.
- **Ruční test GUI bez rušení uživatele:** `tools/gui-test/headless.sh` (headless Sway + virtuální ukazatel), viz `CONTRIBUTING.md`. Po změně rozlišení výstupu nastavit `VP_W`/`VP_H`, aplikaci ukončovat podle PID (ne `pkill -x samar`, viz níže). Kopie debug binárky (1,7 GB) se do `/tmp` nevejde, místo kopie pod jiným názvem použít hardlink v `target/debug/`. Debug build `samar-app` trvá na stroji se 7 GB RAM s `CARGO_BUILD_JOBS=2` desítky minut poprvé a 3–5 minut po změně.
- **Měření snímků:** release build, `WAYLAND_DEBUG=1`, tažení přes `vptr` s `VP_GAP=4`, počet `wl_surface.commit` (postup v `CONTRIBUTING.md`). Headless Sway má na Haswellu strop ~49 snímků/s, rozdíly proto ukazuje spíš čas CPU procesu. Release build celého workspace trvá na tomto stroji ~85 min, po změně v `samar-app` ~3 min.
- **CI je rychlejší než lokální build** (cache závislostí), clippy a testy pro PR běží tam.
- **Kontroly před commitem:**
  - desktop: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  - Android: `clippy --lib -p samar-app` pro cíl `aarch64-linux-android`. Po změně ve `vendor/iced_winit` trvá na slabším stroji přes půl hodiny.
- **`vendor/iced_winit`** je upravená kopie Iced (ADR 0041), **`vendor/winit`** kopie winitu s převodem IME na Androidu (ADR 0042). Úpravy jsou označené komentářem `Samar` a většinou jsou za `cfg(target_os = "android")`.
- **Paměť:** na strojích s 8 GB RAM nespouštět dva buildy Rustu najednou. Jeden build (linker) vezme až 5 GB.
- **Ikona okna na Waylandu:** winit 0.30 `set_window_icon` ignoruje, ikonu bere kompozitor z `app_id` `samar` → `samar.desktop` → `hicolor`. Ikony se generují z `assets/logo/*.svg` skriptem `assets/logo/export.sh` (resvg, ImageMagick).
- **Push změn v `.github/workflows/`** potřebuje token s právem `workflow`. Token, který používá `gh`, ho nemá. Autor commitu musí mít adresu noreply z GitHubu, jinak push odmítne ochrana soukromí e-mailu.
- **Ukončení testované aplikace:** `pkill -x samar` ukončí i nainstalovaný Samar uživatele. Bezpečnější je spustit kopii binárky pod jiným názvem nebo ukončit proces podle PID.
