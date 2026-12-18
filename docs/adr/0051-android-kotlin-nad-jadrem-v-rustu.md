# 0051: Android: rozhraní v Kotlinu nad jádrem v Rustu

- **Stav:** Přijato (2026-12-17)
- **Datum:** 2026-12-17
- **Nahradí (po vydání verze v Kotlinu):** [0041](0041-android-sestaveni.md), [0042](0042-android-ime.md)
- **Souvisí:** [0039](0039-android-dotyk-a-kompaktni-rozlozeni.md), [0004](0004-soubory-jako-zdroj-pravdy.md),
  issue #232, milník Revize

## Kontext

Dnešní Android je stejná aplikace v Rustu a Icedu jako na desktopu, spuštěná v `GameActivity` (ADR 0041,
0042). Funguje: na tabletu i telefonu jde psát česky, klepat, vybírat a švihat. Každá z těch věcí se
ale musela dodělat ručně, protože Iced na Androidu nemá nic z toho, co systém dává nativním aplikacím
zadarmo:

- **Klávesnice a IME.** Skládání, návrhy a diktování vyžadovaly úpravu `winit` (ADR 0042). Zbývá okolní text
  pro IME (velké písmeno na začátku věty), hesla a diktování (#117).
- **Výběr textu, schránka, kontextové menu, okraje a lišty systému** se dělají vlastním kódem
  (`vendor/iced_winit`, #148, #203). Nativní úchyty výběru, lupa a systémová lišta akcí chybí.
- **Úložiště.** Vault je jen v soukromém úložišti aplikace. Složku sdílenou s Obsidianem (Syncthing,
  Nextcloud) otevřít nejde, protože to vyžaduje Storage Access Framework (SAF) s výběrem složky
  v systémovém dialogu a přístupem přes `ContentResolver`. Iced k tomu nemá API.
- **Údržba.** Projekt drží upravené kopie `winit` a `iced_winit` ve `vendor/`. Každá aktualizace Icedu je
  ruční přenos úprav, proto jsou aktualizace závislostí pozastavené (#199).
- **Velikost a start.** APK má 85 MB (wgpu, QuickJS, SQLite v jedné knihovně) a celé rozhraní se kreslí přes GPU.

Autor schválil směr: rozhraní v Kotlinu, jádro v Rustu. Čistý přepis do Kotlinu se nezvažuje, logika
parseru, indexu, dotazů a synchronizace by pak existovala dvakrát a rozcházela by se.

## Varianty

1. **Ponechat Iced v GameActivity.** Žádná nová práce na rozhraní, desktop a Android sdílí všechno.
   SAF, nativní výběr textu a IME by ale dál vznikaly ručně, a to ve forku `winit`. Aktualizace Icedu
   by zůstaly blokované.
2. **Kotlin (Jetpack Compose) nad jádrem v Rustu.** Rozhraní, editor, úložiště a klávesnice jsou
   nativní Android. Rust dodá logiku přes FFI. Rozhraní existuje dvakrát (Iced na desktopu, Compose na
   Androidu), jádro jednou.
3. **Čistý Kotlin.** Zamítnuto autorem (duplicitní logika, viz výše).
4. **Webové rozhraní (WebView) nad Rustem.** V rozporu se zásadou „žádný Electron ani WebView“ (README, ADR 0002).

## Rozhodnutí

Varianta 2. Desktop zůstává v Icedu beze změny. Android dostane novou aplikaci v Kotlinu (Compose)
v `android/`, která volá jádro v Rustu přes jednu knihovnu `samar-ffi` (`cdylib`).

### Rozsah mobilní verze

| Ano | Jak |
|---|---|
| Strom vaultu, rychlé přepínání, fulltext | Compose; data ze `samar-index` |
| Editor Markdownu se zvýrazněním syntaxe | nativní `EditText` / `BasicTextField` se spany ze zvýrazňovače `samar-md` (zdrojový režim) |
| Úkoly: zaškrtnutí, seznam, dotazy `tasks` | úkoly ze `samar-md`, dotazy ze `samar-query` |
| Denní poznámky a šablony | `samar-template`; výpočet cesty denní poznámky se přesune z `samar-app` do jádra |
| Synchronizace WebDAV | `samar-sync` na pozadí (WorkManager) |
| Odkazy, backlinky, tagy, vlastnosti | `samar-index` |
| Diagramy Mermaid, matematika | obrázek PNG vykreslený Rustem (`samar-render`), zobrazený jako bitmapa |

**Vynechá se:** Live Preview (skrývání syntaxe na místě), plátno, kresby Excalidraw a draw.io, graf,
radar, čtečka PDF a EPUB, skripty `samar-js` a rozšíření Wasm, AI agent, Jira. Bloky, které mobil
neumí, zůstanou vidět jako kód, stejně jako u vypnutého modulu (ADR 0009).

### Rozhraní mezi Kotlinem a Rustem

- **Hrubé API, ne objektový strom.** Kotlin volá málo funkcí s jednoduchými daty (řetězce, čísla,
  seznamy záznamů): `openVault(rootFd/uri)`, `search(query)`, `tree()`, `highlight(text) -> spans`,
  `toggleTask(text, line)`, `renderTemplate(...)`, `runTaskQuery(...)`, `sync()`, `renderDiagram(source)`.
  Stav (index, vault) drží Rust za neprůhledným handle.
- **Nástroj: crate `jni`** (MIT OR Apache-2.0, už je v `Cargo.lock` jako závislost Android
  buildu). Hlavičky a převod typů se píšou ručně. API je hrubé (desítka funkcí), takže ruční
  vazby jsou malé. **UniFFI se nepoužije:** má licenci MPL-2.0 (copyleft po souborech), mimo
  pravidlo „jen MIT nebo Apache-2.0“ v `CLAUDE.md`. Složitější data jdou přes hranici jako JSON
  (`serde_json`), aby se převody typů nepsaly pro každý záznam zvlášť.
- **Vystavené crates:** `samar-core`, `samar-md`, `samar-index`, `samar-query`, `samar-template`,
  `samar-sync`, `samar-render` (jen PNG diagramů a vzorců). **Nevystaví se:** `samar-app`
  (Iced), `samar-editor` (editor na Androidu je nativní), `samar-script`, `samar-canvas`, `samar-graph`,
  `samar-reader`, `samar-integrations`.
- Na Iced dál smí záviset jen `samar-app` (pravidlo architektury), takže `samar-ffi` Iced nepotáhne
  a APK bude výrazně menší.

### Úložiště přes SAF

- Uživatel vybere složku dialogem `ACTION_OPEN_DOCUMENT_TREE` a aplikace si podrží oprávnění
  (`takePersistableUriPermission`). Tak jde otevřít tatáž složka, kterou používá Obsidian nebo Syncthing.
- Jádro dnes pracuje s cestami (`std::fs`). Pro SAF jsou dvě cesty:
  1. **Přímé cesty (zvoleno pro první verzi):** Kotlin převede strom na skutečnou cestu (u sdíleného úložiště
     `/storage/emulated/0/...` s oprávněním `MANAGE_EXTERNAL_STORAGE`). Je to jednoduché, ale Google Play
     oprávnění u poznámkových aplikací omezuje.
  2. **Rozhraní úložiště v jádru (později, až bude potřeba):** `samar-core` dostane trait pro čtení, zápis, výpis a přejmenování
     souborů. Desktop ho implementuje přes `std::fs`, Android přes callback do Kotlinu
     (`DocumentsContract`). Je to čistší a funguje bez zvláštních oprávnění, ale znamená to
     zásah do `Vault`, autosave, watcheru a atomického zápisu (temp + rename přes SAF neexistuje).
- **Volba:** první verze použije přímé cesty s `MANAGE_EXTERNAL_STORAGE`. Aplikace se instaluje
  z APK (ne přes Google Play), takže omezení Play neplatí, a jádro zůstane beze změny (`Vault`,
  autosave, watcher i atomický zápis fungují jako na desktopu). Rozhraní úložiště v jádru přijde
  na řadu, až bude potřeba vydání v Google Play nebo vault mimo sdílené úložiště (např. jen
  v poskytovateli dokumentů cloudu); pak s vlastním ADR.
- Index (SQLite) zůstává v soukromém úložišti aplikace (cache mimo vault, ADR 0050).

### Současná verze v GameActivity

- Do vydání Kotlin verze zůstává jen s opravami (žádné nové funkce), jak říká issue #232.
- Po vydání se odstraní: `packaging/android/` v dnešní podobě, `cdylib` a `android_main` v `samar-app`,
  závislost `android-activity` a obě kopie ve `vendor/` (`winit`, `iced_winit`). Úprava `winit`
  pro přetahování souborů na Waylandu (ADR 0044) je ale desktopová. Buď se předá do upstreamu, nebo
  zůstane jako menší kopie. Po odstranění kopií Icedu jde zrušit pozastavení aktualizací (#199).

### Otevřené issues fáze 10

| Issue | Návrh |
|---|---|
| #34 Fáze 10: Android | nechat otevřené jako souhrnné, popis přepsat podle tohoto ADR |
| #109 Test: psaní na softwarové klávesnici | uzavřít jako nahrazené (nativní IME v Kotlinu) |
| #110 Test: dotykové ovládání editoru | uzavřít jako nahrazené |
| #111 Test: kompaktní rozložení a šuplíky | uzavřít jako nahrazené |
| #117 Klávesnice bez IME | uzavřít jako nahrazené (zbytek se týká jen GameActivity) |
| #202 Ztracené klepnutí po Esc v paletě | opravit, pokud vadí v současné verzi, jinak uzavřít jako nahrazené |

Uzavřou se, až Kotlin verze nahradí současnou (do té doby platí pro GameActivity).

## Důsledky

- Rozhraní pro Android vzniká znovu v Kotlinu, rozhraní na desktopu se nemění. Funkce, které chceme na
  obou platformách, se v rozhraní píšou dvakrát; logika jen jednou v Rustu.
- Editor na Androidu je zdrojový režim se zvýrazněním. Live Preview na mobilu nebude, režim čtení
  může později vzniknout jako vykreslení do nativních prvků.
- Do projektu přibude Gradle a Kotlin (`android/`) a sestavení Rustu pro Android přes `cargo-ndk`
  místo vlastního `build-apk.sh`. CI může Android sestavovat (dnes ne, ADR 0041).
- Zmizí kopie `winit` a `iced_winit` a s nimi hlavní důvod zamrzlých aktualizací.
- Rizika: dvojí rozhraní zvyšuje práci na funkcích; SAF zpomaluje práci se soubory (každý přístup
  jde přes `ContentResolver`), proto index a hledání musí zůstat v SQLite, ne nad soubory.

## Rozhodnuté otázky

1. Vazby: **`jni`** (MIT/Apache), ne UniFFI (MPL-2.0).
2. Úložiště: **přímé cesty s `MANAGE_EXTERNAL_STORAGE`** pro první verzi; rozhraní úložiště
   v jádru až s potřebou Google Play.
3. Rozsah mobilní verze podle tabulky výše; vynechané funkce zůstanou na Androidu kódem.

## Doplněk 2026-12-17

Upřesnění po založení crate `samar-ffi` a aplikace v `android/`. Rozhodnutí výše se nemění.

### `unsafe` na hranici JNI

Exporty JNI v `crates/samar-ffi/src/exports.rs` mají `#[unsafe(no_mangle)]` a `extern "system"`,
protože jinak je JVM nenajde. Jde o jediné místo s `unsafe` v celém workspace. Povolené je
atributem `#[allow(unsafe_code)]` u každé funkce zvlášť, takže lint `unsafe_code = "deny"` hlídá
zbytek crate dál a `[lints] workspace = true` zůstává beze změny. Těla exportů jen volají bezpečné
API crate `jni` 0.22 (`EnvUnowned::with_env`) a funkce v `api/`. Blok `unsafe` v crate není.
Panika se zachytí na hranici (`catch_unwind`) a změní se na výjimku Javy. Kdyby se workspace
přepnul na `forbid`, exporty by nešly přeložit.

### Skutečný tvar kontraktu

Závazný popis je v `android/FFI.md` (verze kontraktu 1). Oproti náčrtu v oddílu „Rozhraní mezi
Kotlinem a Rustem“:

- **41 funkcí** jako statické metody `io.github.luquas95.samar.core.SamarCore`. Parametry jsou jen
  `String`, `String?`, `Long`, `Int`, `Boolean` a `Float`. Výsledek je JSON v `String`, PNG
  v `ByteArray`, handle v `Long`, nebo nic.
- **Vault se otevírá cestou** (`openVault(root, cacheDir, globalConfig)`), ne deskriptorem nebo
  URI, podle volby „přímé cesty“ výše. Handle je číslo z registru v Rustu, ne ukazatel. Neplatný
  handle je chyba `invalid_handle`, ne pád.
- **Chyby** jsou výjimka `SamarException` se zprávou `{"code","message"}`. Kódy jsou stálé a jen
  přibývají.
- **Pozice v textu jsou v UTF-16** (indexy `String` v Kotlinu), řádky od 0. Převod na bajty UTF-8
  je jen v `samar-ffi` (`text.rs`).
- **Jádro nečte hodiny.** Dnešek a čas posílá Kotlin (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS`).
- `syncRun` nepotřebuje handle, aby ho mohl spustit WorkManager bez otevřeného vaultu.
- **QuickJS** se do knihovny dostane přes `samar-template` (`{{js: … }}` v šablonách), bez Wasm
  hostitele `samar-script`. Feature `js` crate `samar-ffi` (výchozí) jde vypnout
  (`--no-default-features`), pokud by QuickJS zvětšoval knihovnu nebo komplikoval sestavení.
  Šablony se skripty pak vrátí chybu skriptu, ostatní značky fungují.

### Přesuny do jádra

Aby desktop i Android počítaly totéž, přesunula se ze `samar-app` do jádra tato logika. Desktop
volá přesunutou funkci a chová se stejně:

| Co | Odkud | Kam |
|---|---|---|
| začátek období (den, týden od pondělí, měsíc) | `app/daily.rs::period_start` | `samar_core::Period::start` |
| cesta periodické poznámky | `app/daily.rs::periodic_path` | `samar_template::periodic_path` (kvůli `format_date`) |
| seznam a čtení šablon | `workspace.rs::template_names`, `read_template` | `samar_core::template_names`, `read_template` |
| identita úložiště synchronizace | `app/sync.rs::remote_id` | `samar_sync::engine::remote_id` |
| stavy úkolů vaultu z `[[tasks.status]]` | `app/tasks.rs::settings_of` | `samar_query::tasks::vault_statuses` |

Stavy úkolů jsou v `samar-query`, ne v `samar-core`: potřebují typy `samar-md`, na kterém
`samar-core` nezávisí. `samar-query` už na obou závisí. `samar-template` nově závisí na
`samar-core` (`Period`, `PeriodicNotes`).
