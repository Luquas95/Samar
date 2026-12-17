# 0039: Android: dotykové ovládání editoru a kompaktní rozložení; stav sestavení pro telefon

- **Stav:** Přijato (sestavení APK zatím ne, viz Důsledky; vyřešilo [0041](0041-android-sestaveni.md), viz doplněk)
- **Datum:** 2026-11-26

## Kontext

Fáze 10 přináší Samar na Android. Na Iced a winit to jde, ale desktopová aplikace nemá dotyk (jen myš)
a má tři sloupce, které se na telefonu nevejdou. Část práce (dotyk, rozložení) se dá vyvinout a otestovat na
desktopu, část (sestavení, podpis, úložiště, klávesnice) potřebuje zařízení.

## Rozhodnutí

- **Gesta jako čistý automat** (`editor_view/touch.rs`, bez Icedu, čas dodává volající): klepnutí (prst stojí) =
  klik myší, dlouhý stisk (450 ms) = vybrat slovo a další tažení rozšiřuje výběr, tažení = posun textu,
  rychlé vodorovné tažení (≥ 80 bodů, do 400 ms, převážně vodorovné) = švihnutí. Hlídá se jeden prst.
- **Dotyk jako myš:** widget editoru převádí gesta na syntetické stisky a uvolnění myši, takže pro dotyk platí
  stejná logika jako pro myš (úkoly, odkazy, sbalování, bloky). Švihnutí je `Action::Swipe` pro aplikaci.
- **Kompaktní rozložení** (`app/mobile.rs`): okno užší než 720 bodů ukáže jen editor s lištou (☰ a ⋮) a šuplíky,
  které se vysunou přes něj (vlevo strom, vpravo pravý panel, nejvýš 86 % šířky, neprůhledné, zbytek ztmavený).
  Švihnutí doprava otevře levý nebo zavře pravý šuplík, doleva naopak; výběr poznámky šuplík zavře. Funguje i na
  úzkém okně desktopu. Velikost okna přichází z `window::resize_events`.
- **Klávesnice a IME:** editor už zpracovává události `InputMethod` (preedit, potvrzení, kurzor pro okno
  kandidátů), což stačí i pro softwarovou klávesnici; ověřit na zařízení (a na desktopu s fcitx5).

## Důsledky

- **Hotové a otestované na desktopu:** automat gest (8 testů), šuplíky a švihnutí (5 testů), snímky úzkého okna.
- **Nehotové (issue zůstává otevřené):**
  - **Sestavení pro Android (`aarch64-linux-android`) nefunguje.** Zkoušeno s NDK r27c: první překážka je
    `rquickjs-sys`, který pro Android nemá předpřipravené vazby (`bindings/aarch64-linux-android.rs`); potřebuje
    funkci `bindgen` a `libclang` na stroji sestavení. Další pravděpodobné překážky (neověřeno): `wasmtime`,
    `trash`, `rfd`, `ring`/`rusqlite` s C kódem, vstupní bod `android_main` a `cdylib` (crate je jen binárka).
  - Podepsané APK, přístup k vaultu přes SAF a úložiště aplikace.
  - Kontextové menu a lišta nad klávesnicí; setrvačné rolování; bez gest více prsty (přiblížení).
  - Ověření dotyku, klávesnice a gest na skutečném telefonu (issue se štítkem `Test`).
- Návrh dalšího postupu: nejdřív oddělit `samar-script` (QuickJS) a Wasm za funkce, které Android vypne, nebo dodat
  vazby `rquickjs`; pak `cdylib` s `android_main` (winit `android-native-activity`) a sestavení přes `cargo-ndk`.

## Doplněk 2026-12-17

Sestavení pro Android dnes funguje: [ADR 0041](0041-android-sestaveni.md) vyřešilo vazby QuickJS,
`trash`, `rfd` a `android_main`, [ADR 0042](0042-android-ime.md) přešlo z `NativeActivity` na
`GameActivity` kvůli IME. APK je ověřené na tabletu i telefonu; kontextové menu a lišta nad
klávesnicí přibyly v #204. Vault je dál jen v úložišti aplikace (bez SAF). Další směr Androidu je
aplikace v Kotlinu nad jádrem v Rustu ([ADR 0051](0051-android-kotlin-nad-jadrem-v-rustu.md),
rozpracováno); tato verze dostává jen opravy.
