# 0042: Android: vstup přes IME (diakritika, návrhy, diktování)

- **Stav:** Přijato (2026-12-12)
- **Datum:** 2026-12-11
- **Souvisí:** [0039](0039-android-dotyk-a-kompaktni-rozlozeni.md), [0041](0041-android-sestaveni.md), issue #117

## Kontext

APK spouští `android.app.NativeActivity` bez Java kódu (ADR 0041). Ta nevrací žádné `InputConnection`, takže
softwarová klávesnice (Gboard) posílá jen `KeyEvent` pro znaky s keycode. Na tabletu (#109) proto nejde napsat
česká diakritika (ě, š, č…), chybí návrhy, automatická oprava, velké písmeno na začátku věty, diktování
i emoji. Editor přitom IME umí: na desktopu přijímá `iced::InputMethod` (preedit a commit).

Ověřený stav knihoven (zdroje v registru cargo):

- `android-activity` 0.6.1 s funkcí `game-activity` umí IME přes `GameTextInput`: posílá
  `InputEvent::TextEvent(TextInputState)` (text, výběr, skládaný úsek) a nabízí `text_input_state`,
  `set_text_input_state` a `set_ime_editor_info`. Na straně APK potřebuje Java knihovnu
  `androidx.games:games-activity:4.4.0` (Apache-2.0). `GameActivity` dědí z `AppCompatActivity`, takže s ní
  přijde i AndroidX (`appcompat`, `core` a jejich závislosti).
- `winit` 0.30.13 má funkci `android-game-activity`, ale `InputEvent::TextEvent` **zahazuje**
  (`warn!("Unknown android_activity input event")`). `set_ime_allowed` jen ukáže klávesnici. Události
  `WindowEvent::Ime` tedy na Androidu nevznikají ani s GameActivity.
- Iced 0.14 IME události z winitu předává (`InputMethod`), na desktopu to funguje.

## Zvažované varianty

1. **GameActivity + úprava winitu (kopie ve `vendor/`).** V android backendu winitu převést `TextEvent` na
   `Ime::Preedit` / `Ime::Commit`. Text mimo skládaný úsek se odešle jako commit a stav IME se pak vyprázdní.
   Skládaný úsek se posílá jako preedit. Editor zůstává beze změny.
   - Plus: standardní cesta, kterou winit sám zamýšlí. Jakmile winit podporu přidá, kopie se smaže
     (stejně jako `vendor/iced_winit`).
   - Minus: druhá vendorovaná knihovna (celý winit, mění se v něm jen android backend). APK potřebuje
     dex s GameActivity a AndroidX, tedy `d8` a stažení AAR z Google Maven v `build-apk.sh` (nebo přechod na
     Gradle). APK naroste o jednotky MB.
2. **GameActivity bez úpravy winitu, čtení stavu z aplikace.** Samar si v `android_main` drží `AndroidApp`
   a při každé události okna porovná `text_input_state()` s posledním stavem.
   - Plus: žádná další kopie knihovny.
   - Minus: winit `TextEvent` po zahození nijak nehlásí a Iced se nemusí probudit. Vstup by se zpožďoval
     nebo ztrácel. Křehké.
3. **Vlastní aktivita v Javě (podtřída `NativeActivity`) s vlastním `InputConnection`.** Neviditelný
   `View` s `onCreateInputConnection` posílá text přes JNI do Rustu a odtud jako uživatelská událost do Iced.
   - Plus: žádný AndroidX, malé APK, plná kontrola (typ vstupu, akce Enter).
   - Minus: vlastní Java a JNI kód. Správné chování `InputConnection` (skládání, mazání, výběr, návrhy) je
     pracné a liší se mezi klávesnicemi. To je přesně práce, kterou za nás dělá `GameTextInput`.
4. **Počkat na winit 0.31 / Iced s Androidem.** Žádná práce teď, ale termín i rozsah podpory IME jsou
   neznámé a Samar na Androidu zatím nejde rozumně používat v češtině.

## Rozhodnutí

Volíme **variantu 1**: GameActivity a malou úpravu android backendu winitu ve `vendor/winit`
(`[patch.crates-io]`). Postup:

1. `build-apk.sh` stáhne (s ověřením SHA-256) AAR `games-activity` 4.4.0 a jeho závislosti z Google Maven,
   převede `classes.jar` přes `d8` na `classes.dex` a přibalí ho do APK. Manifest: aktivita
   `com.google.androidgamesdk.GameActivity`, `hasCode="true"`, téma `Theme.AppCompat.NoActionBar`.
2. `samar-app` pro Android přepne winit a `android-activity` z `native-activity` na `game-activity`.
3. `vendor/winit`: `InputEvent::TextEvent` → `Ime::Enabled` (poprvé), `Ime::Preedit(skládaný text, kurzor)`
   a `Ime::Commit(text mimo skládaný úsek)`, pak `set_text_input_state` s prázdným textem.
   `set_ime_allowed(true)` navíc nastaví `set_ime_editor_info` (víceřádkový text, bez akce Enter, aby Enter
   vložil nový řádek).
4. Ruční test na tabletu: diakritika z dlouhého stisku, návrhy, diktování, emoji, Backspace v preeditu.

Pokud by se AndroidX ukázal jako příliš velký nebo nepřeložitelný bez Gradlu, další volbou je varianta 3.

## Důsledky

- Na Androidu funguje plnohodnotný vstup z klávesnice: diakritika, návrhy, diktování, emoji.
- Přibude `vendor/winit` (MIT/Apache-2.0) s popsanou změnou. Smaže se, až ji winit převezme. Je dobré
  změnu nabídnout upstreamu.
- APK obsahuje Java kód (dex z AndroidX a GameActivity, Apache-2.0) a sestavení potřebuje `d8` z build-tools
  a stažení artefaktů z Google Maven (jednou, s kontrolou hashů).
- Odsazení podle „content rect“ (#148) je potřeba přezkoušet, protože AppCompat téma mění dekoraci okna.
  Souvisí to s edge-to-edge u Androidu 15 (`targetSdk 35`).

## Implementace (#117)

- `vendor/winit` je kopie winit 0.30.13 (Apache-2.0, bez příkladů a testů). Změny jsou označené `Samar`
  v `src/platform_impl/android/mod.rs`. Převod stavu textu je v `src/platform_impl/android/ime.rs` bez
  závislosti na Androidu a testuje se na desktopu (`crates/samar-app/tests/android_ime.rs`).
- Indexy výběru a skládaného úseku z `GameTextInput` jsou v jednotkách UTF-16 (indexy řetězce v Javě)
  a převádějí se na bajty UTF-8.
- Buffer IME se po commitu **nemaže**: `InputConnection.setState` v GameTextInput volá `restartInput()`
  a klávesnice by po každém písmenu začínala znovu (ověřeno na tabletu: Gboard pak posílal každé
  písmeno jako hotový text bez skládání a návrhů). Smyčka si místo toho pamatuje text mimo skládaný
  úsek, který editor už dostal, a nový stav s ním porovná: přírůstek je `Ime::Commit`, úbytek (Backspace
  přes `deleteSurroundingText`, automatická oprava, znovu rozepsané předchozí slovo) je odpovídající
  počet kláves Backspace. Buffer se vyprázdní jen při novém povolení IME (klepnutí do editoru, kurzor
  se mohl přesunout) a když přeroste 2000 bajtů bez rozepsaného slova.
- `set_ime_allowed(true)` nastaví `TYPE_CLASS_TEXT | MULTI_LINE | AUTO_CORRECT`, akci `None`
  a `IME_FLAG_NO_ENTER_ACTION | IME_FLAG_NO_FULLSCREEN` (na šířku bez klávesnice přes celou obrazovku).
  Pole pro heslo (`ImePurpose::Password`) dostane `TYPE_TEXT_VARIATION_PASSWORD | NO_SUGGESTIONS`
  a `IME_FLAG_NO_PERSONALIZED_LEARNING`, aby klávesnice tajné údaje nenabízela ani se z nich neučila.
- Enter ze softwarové klávesnice přijde jako text `"\n"`. Editor ho převede na `Action::Newline`, takže
  pokračuje seznam stejně jako po hardwarovém Enteru.
- Java knihovny: GameActivity 4.4.0 a AppCompat 1.3.1 s tranzitivními závislostmi (27 artefaktů,
  poslední řada AndroidX bez Kotlinu, `classes.dex` 2,5 MB). Verze a SHA-256 jsou v
  `packaging/android/maven.lock`. `build-apk.sh` je stáhne do `target/android-maven`, zdroje AAR
  přilinkuje přes `aapt2` (`--auto-add-overlay`, třídy R přes `--extra-packages`) a vše převede `d8`.
  Manifesty knihoven se neslučují: AppCompat 1.3.1 ani AndroidX Core 1.6.0 nepotřebují vlastní komponenty.
- Téma `Samar` dědí z `Theme.AppCompat.NoActionBar` s černým pozadím okna.
- Aktivita je `SamarActivity` (`packaging/android/java`), podtřída GameActivity, která zapne
  `WindowCompat.setDecorFitsSystemWindows(window, true)`. Okno GameActivity se jinak kreslí pod stavový
  řádek i navigační lištu (na tabletu povrch 2560×1600 přes obě lišty). Takto je povrch jen ve volné
  ploše a `adjustResize` ho zmenší i nad klávesnicí. `build-apk.sh` přeloží Java zdroje proti knihovnám
  a třídám R a přidá je do `classes.dex`.
- `SamarActivity.dispatchKeyEvent` posílá navigační klávesy (šipky, Home, End, Page Up/Down) rovnou do
  `onKeyDown`/`onKeyUp` GameActivity, tedy do aplikace. GameTextInput by jimi posouval kurzor jen ve
  svém bufferu a šipky Gboardu by v editoru nefungovaly (ověřeno na tabletu).
- Emoji: Android 13+ má `NotoColorEmoji.ttf` ve formátu COLRv1, který vykreslování textu neumí. Pokud
  existuje `NotoColorEmojiLegacy.ttf` (bitmapy CBDT, stejná rodina), načte se jen to (`fonts.rs`).
- Odsazení (#148): „content rect“ GameActivity je poloha povrchu v okně, `vendor/iced_winit` proto
  počítá okraje relativně k povrchu (při `setDecorFitsSystemWindows(true)` nulové).
- Známé omezení: IME nevidí text editoru před místem, kde psaní začalo. Velké písmeno na začátku věty
  klávesnice pozná jen v rámci toho, co se napsalo od posledního klepnutí do editoru.

## Doplněk 2026-12-17

- `packaging/android/maven.lock` má dnes **28** artefaktů, ne 27.
- Ruční test #109 (2026-12-17) ukázal, že rozepsané slovo (preedit) v editoru vidět není, i když
  klávesnice nabízí návrhy. Diktování zůstává neověřené (#117).
- Po vydání aplikace v Kotlinu ([ADR 0051](0051-android-kotlin-nad-jadrem-v-rustu.md)) tuto ADR
  nahradí nativní IME Androidu.
