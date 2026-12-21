# Kontrakt jádra pro Android (FFI)

Hranice mezi aplikací v Kotlinu (`android/`) a jádrem v Rustu (`crates/samar-ffi`), podle
ADR 0051. Tento soubor je **závazný** pro obě strany. Každá změna funkce nebo tvaru JSON se
promítne na třech místech zároveň:

1. `crates/samar-ffi/src/exports.rs` (export JNI) a `src/dto.rs` (tvary JSON),
2. `android/app/src/main/java/io/github/luquas95/samar/core/` (`SamarCore.kt`, `Models.kt`, obálky),
3. tento soubor.

Nekompatibilní změna zvýší `CONTRACT_VERSION` (Rust `samar_ffi::CONTRACT_VERSION`, Kotlin
`SamarCore.CONTRACT_VERSION`). Verze kontraktu je teď **2** (2: téma diagramů v `renderMermaid`
a `readingHtml`, počty poznámek ve složkách v `tree`; issue #300).

## Obecná pravidla

### Knihovna a třída

- Knihovna: `libsamar_ffi.so` (`System.loadLibrary("samar_ffi")`), sestavuje ji cargo-ndk
  z crate `samar-ffi` (úloha `cargoNdk` v `app/build.gradle.kts`).
- Funkce jsou statické metody `io.github.luquas95.samar.core.SamarCore` (`object` s
  `@JvmStatic external fun`). Export JNI se jmenuje
  `Java_io_github_luquas95_samar_core_SamarCore_<jméno>`.
- Hrubé API: parametry jsou jen `String`, `String?`, `Long`, `Int`, `Boolean`, `Float`.
  Výsledek je `String` (JSON), `ByteArray` (PNG), `Long` (handle) nebo nic (`Unit`).
  Rust nesahá na objekty Javy (kromě vyhození výjimky).

### Handle vaultu

- `openVault` vrací **neprůhledný `Long`** (≥ 1). Není to ukazatel: Rust drží registr
  `číslo → stav vaultu` (`src/handle.rs`). Neplatný nebo zavřený handle dá chybu
  `invalid_handle`, nikdy pád.
- `closeVault` handle uvolní; volání, které už běží, doběhne (stav drží `Arc`).
- Stav vaultu: `Vault` (soubory), index SQLite (cache v `cacheDir`), načtené nastavení,
  rozepsané poznámky (`NoteSession` pro zjištění cizích změn). V aplikaci je otevřený nejvýš
  jeden vault (`VaultManager`), ale jádro jich zvládne víc.

### Vlákna

- **Všechny funkce blokují** volající vlákno. Z hlavního vlákna se nevolají. Volají se přes
  obálky: `VaultRepository` (vault, `Dispatchers.IO`) a `CoreTools` (bez vaultu,
  `Dispatchers.Default`, synchronizace `Dispatchers.IO`).
- Jádro je vláknově bezpečné. Zámky v pořadí nastavení → index → rozepsané poznámky.
  Index je jedno spojení SQLite za zámkem, takže dotazy na index jdou za sebou.
- Dlouhé funkce: `syncIndex` (první sestavení indexu velkého vaultu), `syncRun` (síť),
  `renameEntry` s přepisem odkazů, `renderMermaid`. Krátké (pod 10 ms u běžné poznámky):
  `highlight`, `completionAt`, `properties`, `setProperty`, `linkAt`, `toggleTask`.
- Zrušení korutiny nativní volání nepřeruší: doběhne a výsledek se zahodí.

### Chyby

Chyba se hlásí **výjimkou** `io.github.luquas95.samar.core.SamarException`. Zpráva výjimky
(konstruktor `SamarException(String)`) je JSON:

```json
{"code":"not_found","message":"Soubor Projekty/Úvod.md neexistuje."}
```

`message` je česky a jde rovnou ukázat uživateli. `code` určuje reakci:

| `code` | Kdy | Reakce v aplikaci |
|---|---|---|
| `invalid_argument` | špatný parametr (záporný limit, neznámé období, neplatný JSON) | chyba v kódu aplikace |
| `invalid_handle` | handle zavřený nebo neznámý | otevřít vault znovu |
| `not_found` | soubor nebo složka neexistuje | obnovit strom |
| `already_exists` | cíl vytvoření nebo přejmenování existuje | nabídnout jiné jméno |
| `outside_vault` | cesta vede mimo vault (`..`, absolutní) | chyba v kódu aplikace |
| `permission_denied` | systém odepřel přístup | požádat o „Přístup ke všem souborům“ |
| `io` | jiná chyba disku | ukázat zprávu |
| `invalid_file` | soubor není UTF-8 a podobně | ukázat zprávu, neotevírat |
| `changed` | soubor se mezitím změnil (`toggleTaskInFile`, index) | obnovit, zkusit znovu |
| `index` | chyba SQLite indexu | nabídnout sestavení znovu (`syncIndex(rebuild=true)`) |
| `config` | chyba zápisu nastavení | ukázat zprávu |
| `template` | chyba šablony | ukázat zprávu |
| `sync` | chyba synchronizace (síť, přihlášení, šifrování) | ukázat zprávu, zkusit později |
| `render` | diagram nebo vzorec nejde vykreslit | ukázat zdroj s chybou |
| `not_implemented` | funkce zatím nemá tělo | „Funkce zatím není hotová“ |
| `panic` | panika v Rustu, zachycená na hranici | ukázat zprávu, aplikace běží dál |
| `internal` | jiná chyba hranice (JNI, nečekaný JSON) | ukázat zprávu |

Na straně Rustu (`src/bridge.rs`):

- tělo každého exportu běží v `catch_unwind`, takže panika se změní na `panic` a přes hranici
  JNI nikdy nepřejde;
- při chybě se vyhodí `SamarException` a funkce vrátí výchozí hodnotu (`null`, `0`, prázdné
  pole), kterou JVM kvůli výjimce zahodí;
- když nejde vyhodit ani `SamarException` (třída chybí), `jni` vyhodí `RuntimeException`.

Na straně Kotlinu (`core/CoreCall.kt`): obálky `coreCall` převedou `RuntimeException`,
`LinkageError` (chybí knihovna) a chybu dekódování JSON na `SamarException(INTERNAL)`.
Obrazovky tak chytají jen `SamarException`.

Konflikt při ukládání **není** chyba, ale výsledek (`SaveResult.saved = false`).

### Text, pozice a cesty

- **Pozice v textu jsou v jednotkách UTF-16**, tedy indexy `String` v Kotlinu. Rust si je
  převádí na bajty UTF-8 (`src/text.rs`). Rozsahy jsou polootevřené `[start, end)`.
- **Řádky** se počítají od 0. Řádek je úsek mezi `\n`; koncové `\r` k obsahu řádku nepatří.
- Text poznámky má v aplikaci vždy konce `\n` a žádný BOM. `readNote` hlásí, jakou podobu má
  soubor (`bom`, `crlf`), a `saveNote` ji zachová.
- **Cesty** jsou relativní ke kořeni vaultu, oddělovač `/`, bez úvodního `/`
  (`Projekty/Úvod.md`). Absolutní cesty berou jen `openVault` a `syncRun`.

### Data a časy

Jádro **nečte hodiny ani časové pásmo**. Kotlin posílá místní čas (`CoreDates`):

| Formát | Příklad | Kde |
|---|---|---|
| `YYYY-MM-DD` | `2026-12-17` | `today` (úkoly), `date` (periodické poznámky) |
| `YYYY-MM-DDTHH:MM:SS` | `2026-12-17T08:30:00` | `now` (šablony) |
| `YYYY-MM` | `2026-12` | `periodicMonth` |
| `YYYY-MM-DD HH-MM` | `2026-12-17 08-30` | `SyncRequest.now` (názvy kopií při konfliktu) |

Data v odpovědích (úkoly, kalendář) mají tvar `YYYY-MM-DD`.

### JSON

- Klíče v `camelCase`. Volitelná pole se posílají jako `null`, nevynechávají se.
- Výčty jsou malými písmeny s pomlčkou (`in-progress`, `name-asc`).
- Kotlin dekóduje s `ignoreUnknownKeys` a `coerceInputValues` (`CoreJson`). Nové pole
  v jádru proto starší aplikaci nerozbije a neznámá hodnota výčtu dá `UNKNOWN`.
  Přidání pole je kompatibilní změna, přejmenování nebo odebrání ne.

### Výjimka z pravidla `unsafe_code`

Workspace zakazuje `unsafe` (`unsafe_code = "deny"` ve `[workspace.lints.rust]`, pravidlo
v `CLAUDE.md`). Exporty JNI ale musí mít `#[unsafe(no_mangle)]` a `extern "system"`, jinak je
JVM nenajde. Výjimka platí **jen** pro funkce v `crates/samar-ffi/src/exports.rs`: každá má
`#[allow(unsafe_code)]` a soubor má komentář s odůvodněním. Jiný `unsafe` v crate není: JNI
obsluhuje bezpečné API knihovny `jni` 0.22 (`EnvUnowned::with_env`).

Úroveň `deny` jde přebít atributem `allow` u jednotlivé funkce, takže crate dědí
`[lints] workspace = true` beze změny. Kdyby se workspace přepnul na `forbid`, exporty by
nešly přeložit.

Výjimku je potřeba zapsat jako **dodatek k ADR 0051** (úkol R7 v `PLAN.md`). Text dodatku:

> **Dodatek: `unsafe` na hranici JNI.** Exporty JNI v `crates/samar-ffi/src/exports.rs` mají
> `#[unsafe(no_mangle)]`, protože jinak je JVM nenajde. Jde o jediné místo s `unsafe` v celém
> workspace. Povolené je atributem `#[allow(unsafe_code)]` u každé funkce zvlášť, takže lint
> hlídá zbytek crate dál. Těla exportů jen volají bezpečné API crate `jni` a funkce v `api/`.
> Panika se zachytí na hranici (`catch_unwind`) a změní se na výjimku Javy.

## Funkce

Celkem **61 funkcí**. Sloupec „Stav“ říká, jak daleko je tělo v Rustu:

- **hotové**: tělo je napsané včetně testů v Rustu a sestavené pro arm64-v8a (symbol je v knihovně
  z APK); za běhu na zařízení zatím neověřené.

Žádná funkce už nevrací `not_implemented` (úkoly R1–R3 hotové 2026-12-17). Kód chyby
v kontraktu zůstává pro budoucí rozpracované funkce.

Signatury jsou v Kotlinu a v `exports.rs` hotové pro všechny funkce.

| # | Funkce | Vault | Výsledek | Stav |
|---|---|---|---|---|
| 1 | `version` | – | `VersionInfo` | hotové |
| 2 | `openVault` | – | `Long` | hotové |
| 3 | `closeVault` | ano | – | hotové |
| 4 | `vaultInfo` | ano | `VaultInfo` | hotové |
| 5 | `syncIndex` | ano | `IndexReport` | hotové |
| 6 | `tree` | ano | `TreeEntry[]` | hotové |
| 7 | `listFolders` | ano | `string[]` | hotové |
| 8 | `readNote` | ano | `NoteContent` | hotové |
| 9 | `saveNote` | ano | `SaveResult` | hotové |
| 10 | `checkExternal` | ano | `"unchanged"`… | hotové |
| 11 | `createNote` | ano | `CreatedNote` | hotové |
| 12 | `createFolder` | ano | – | hotové |
| 13 | `planRename` | ano | `RenamePlan` | hotové |
| 14 | `renameEntry` | ano | `RenameResult` | hotové |
| 15 | `trashEntry` | ano | – | hotové |
| 16 | `quickSwitch` | ano | `SwitchHit[]` | hotové |
| 17 | `search` | ano | `SearchHit[]` | hotové |
| 18 | `highlight` | – | `HighlightResult` | hotové |
| 19 | `completionAt` | – | `Completion?` | hotové |
| 20 | `suggestLinks` | ano | `LinkSuggestion[]` | hotové |
| 21 | `suggestTags` | ano | `TagCount[]` | hotové |
| 22 | `linkAt` | ano | `LinkTarget?` | hotové |
| 23 | `backlinks` | ano | `Backlink[]` | hotové |
| 24 | `outgoingLinks` | ano | `OutgoingLink[]` | hotové |
| 25 | `tags` | ano | `TagCount[]` | hotové |
| 26 | `notesWithTag` | ano | `string[]` | hotové |
| 27 | `properties` | – | `PropertiesResult` | hotové |
| 28 | `setProperty` | – | `TextEdit?` | hotové |
| 29 | `toggleTask` | ano | `TextEdit?` | hotové |
| 30 | `toggleTaskInFile` | ano | – | hotové |
| 31 | `runTaskQuery` | ano | `TaskQueryResult` | hotové |
| 32 | `periodicNote` | ano | `PeriodicNote` | hotové |
| 33 | `periodicMonth` | ano | `CalendarMonth` | hotové |
| 34 | `listTemplates` | ano | `string[]` | hotové |
| 35 | `templateQuestions` | ano | `TemplateQuestion[]` | hotové |
| 36 | `renderTemplate` | ano | `RenderedTemplate` | hotové |
| 37 | `readConfig` | ano | objekt | hotové |
| 38 | `writeSetting` | ano | `string[]` | hotové |
| 39 | `syncRun` | – (cesta) | `SyncReport` | hotové |
| 40 | `renderMermaid` | – | PNG | hotové |
| 41 | `renderMath` | – | PNG | hotové |
| 42 | `editorOptions` | ano | `EditorOptions` | hotové |
| 43 | `homepage` | ano | `string \| null` | hotové |
| 44 | `newNoteFolder` | ano | `string` | hotové |
| 45 | `deletedItems` | ano | `DeletedItems` | hotové |
| 46 | `restoreTrashed` | ano | `string` | hotové |
| 47 | `purgeTrashed` | ano | – | hotové |
| 48 | `restoreOrphan` | ano | `string` | hotové |
| 49 | `forgetHistory` | ano | – | hotové |
| 50 | `noteVersions` | ano | `NoteVersion[]` | hotové |
| 51 | `readVersion` | ano | `string` | hotové |
| 52 | `recordVersion` | ano | `bool` | hotové |
| 53 | `diffLines` | – | `DiffLine[]` | hotové |
| 54 | `modules` | ano | `ModuleInfo[]` | hotové |
| 55 | `setModule` | ano | `ModuleToggle` | hotové |
| 56 | `readingHtml` | ano | `ReadingHtml` | hotové |
| 57 | `headings` | – | `NoteHeading[]` | hotové |
| 58 | `exportHtml` | ano | `string` | hotové |
| 59 | `exportPdf` | ano | PDF | hotové |
| 60 | `importAttachment` | ano | `StoredAttachment` | hotové |
| 61 | `unlinkedMentions` | ano | `Mention[]` | hotové |

Funkce 42–44 a 45–61 přibyly později (popis v oddílech Nastavení a dál od Koše); přidání funkcí
kontrakt neruší, verze zůstává 1 (knihovna a aplikace se vždy dodávají spolu v jednom APK).
Pole `recurrenceText` v `Task` (opakování česky) přibylo se stejným pravidlem.

V popisech níže je „Rust“ funkce v `crates/samar-ffi/src/api/` a „jádro“ funkce v ostatních
crates, které tělo volá.

---

### Vault a index

#### 1. `version(): String` → `VersionInfo`

Verze kontraktu a jádra. `VaultManager.open` ji ověří před otevřením vaultu
(`CoreTools.version`): když kontrakt nesedí, vyhodí `internal`.

```json
{"contract":2,"core":"0.1.0"}
```

Rust: `vault::version`. Jádro: `CARGO_PKG_VERSION`. Chyby: žádné.

#### 2. `openVault(root: String, cacheDir: String, globalConfig: String): Long`

Otevře vault ve složce `root` (absolutní cesta, např. `/storage/emulated/0/projekty`).
Index SQLite uloží do `cacheDir` (soukromá cache aplikace, podsložka podle cesty vaultu).
Globální nastavení čte ze souboru `globalConfig` (`filesDir/config.toml`, nemusí existovat).
Index jen otevře, **nenaplní** ho: potom je potřeba zavolat `syncIndex`.

Rust: `vault::open` → `handle::VaultState::open`. Jádro: `samar_core::Vault::open`,
`Vault::with_cache_base`, `VaultConfig::load_layered`, `samar_index::Index::open`,
`Index::set_options` (vyloučené složky z nastavení).

Chyby: `invalid_argument` (prázdná cesta), `not_found` (složka neexistuje nebo to není
složka), `permission_denied`, `index`, `io`. Varování z nastavení chybu nezpůsobí, vrací je
`vaultInfo`.

#### 3. `closeVault(handle: Long)`

Uvolní handle. Neznámý handle nevadí. Rust: `handle::remove`.

#### 4. `vaultInfo(handle): String` → `VaultInfo`

```json
{
  "name": "projekty",
  "root": "/storage/emulated/0/projekty",
  "warnings": ["config.toml: neznámá volba „tasks.foo“"],
  "taskStatuses": [
    {"symbol":" ","name":"Todo","kind":"todo","next":"x"},
    {"symbol":"x","name":"Done","kind":"done","next":" "},
    {"symbol":"/","name":"In Progress","kind":"in-progress","next":"x"},
    {"symbol":"-","name":"Cancelled","kind":"cancelled","next":" "}
  ]
}
```

`kind` je jedno z `todo`, `in-progress`, `done`, `cancelled`, `non-task`. Stavy úkolů se
počítají z nastavení `[tasks]` stejně jako na desktopu.

Rust: `vault::info`, `tasks::statuses_of`. Jádro: `samar_core::TaskStatuses`,
`VaultConfig::tasks`.

#### 5. `syncIndex(handle, rebuild: Boolean): String` → `IndexReport`

Srovná index s diskem: přidá nové soubory, aktualizuje změněné a smaže zmizelé. S `rebuild`
index zahodí a sestaví znovu. Volá se po otevření vaultu, po návratu do aplikace
(`onResume`), po synchronizaci a po chybě `index`.

```json
{"added":12,"updated":1,"removed":0,"unchanged":340}
```

Rust: `vault::sync_index`. Jádro: `Index::sync`, `Index::rebuild`. Chyby: `index`, `io`,
`permission_denied`.

#### 6. `tree(handle, expandedJson: String, sort: String): String` → `TreeEntry[]`

Řádky stromu v pořadí zobrazení: obsah složky je jen u rozbalených. `expandedJson` je JSON
pole cest rozbalených složek (`["Projekty","Projekty/2026"]`). `sort` je `name-asc`,
`name-desc` nebo `modified`. Složky jsou vždy první. Skryté a vyloučené položky
(`.samar`, `.git`) se vynechávají. Složka má navíc `count`: počet poznámek v ní včetně
podsložek (panel ho ukazuje vpravo u složky).

```json
[
  {"path":"Projekty","name":"Projekty","depth":0,"kind":"folder","count":1},
  {"path":"Projekty/Úvod.md","name":"Úvod","depth":1,"kind":"note"},
  {"path":"denik.md","name":"denik","depth":0,"kind":"note"},
  {"path":"obr.png","name":"obr.png","depth":0,"kind":"attachment"}
]
```

`kind`: `folder`, `note` (`.md`), `document` (ostatní textové, např. `.canvas`),
`attachment` (ostatní). `name` je jméno k zobrazení: u poznámek bez `.md`; jméno souboru je
poslední část `path`.

Rust: `vault::tree`. Jádro: `Vault::tree`, `SortMode`, `DocumentKind`. Chyby:
`invalid_argument` (neznámé řazení, špatný JSON), `io`.

#### 7. `listFolders(handle): String` → `string[]`

Všechny složky vaultu (pro výběr cíle přesunu a nové poznámky), abecedně, bez kořene:
`["Projekty","Projekty/2026"]`. Rust: `vault::list_folders`. Jádro: `Vault::list_folders`.

### Poznámky a soubory

#### 8. `readNote(handle, path): String` → `NoteContent`

Přečte poznámku. Jádro si zapamatuje její obsah a čas změny (`NoteSession`), aby při uložení
poznalo změnu z jiného programu.

```json
{"path":"Projekty/Úvod.md","text":"# Úvod\n\nText.\n","bom":false,"crlf":false}
```

Rust: `notes::read`. Jádro: `samar_core::NoteSession::open`. Chyby:
`not_found`, `invalid_file` (není UTF-8), `permission_denied`, `io`. Neexistující poznámka
(třeba smazaná mimo aplikaci) je `not_found` s českou zprávou „Poznámka „…“ neexistuje
(smazaná nebo přesunutá mimo aplikaci).“ a z indexu se rovnou odstraní.

#### 9. `saveNote(handle, path, text, overwrite: Boolean): String` → `SaveResult`

Uloží text atomicky (dočasný soubor a přejmenování) v původní podobě (BOM, CRLF). Pokud
soubor mezitím změnil jiný program a `overwrite` je `false`, neuloží a vrátí konflikt.
Aplikace pak nabídne „Přepsat“ (`overwrite = true`) nebo „Načíst znovu“. Bez předchozího
`readNote` založí sezení samo. Po uložení aktualizuje index (chyba indexu se ignoruje).

```json
{"saved":true,"conflict":null}
{"saved":false,"conflict":"modified"}
{"saved":false,"conflict":"deleted"}
```

Rust: `notes::save`. Jádro: `NoteSession::save`/`save_overwriting`, `Index::update_file`.
Chyby: `not_found` (složka zmizela), `permission_denied`, `io`, `outside_vault`.

#### 10. `checkExternal(handle, path): String` → `"unchanged" | "modified" | "deleted"`

Změnil soubor někdo jiný od posledního čtení nebo uložení? Volá se při návratu do aplikace
a po synchronizaci. Výsledek je JSON řetězec, např. `"modified"`. Bez sezení vrací
`"unchanged"`.

Rust: `notes::check_external`. Jádro: `NoteSession::check_external`.

#### 11. `createNote(handle, path): String` → `CreatedNote`

Založí prázdnou poznámku. `path` musí končit `.md`. Vrátí šablonu, která k poznámce patří
podle pravidel `[templates]` (složka → šablona), nebo `null`. Aplikace ji pak může vyplnit
přes `renderTemplate`.

```json
{"path":"Projekty/Nová poznámka.md","template":"Projekt"}
```

Rust: `notes::create`. Jádro: `Vault::create_note`, `VaultConfig::template_for`. Chyby:
`already_exists`, `invalid_argument` (jiná přípona), `outside_vault`, `io`.

#### 12. `createFolder(handle, path)`

Založí složku včetně nadřazených. Rust: `notes::create_folder`. Jádro:
`Vault::create_folder`. Chyby: `already_exists`, `outside_vault`, `io`.

#### 13. `planRename(handle, from, to): String` → `RenamePlan`

Co by přejmenování nebo přesun změnil. Na disku nic nemění. Slouží pro potvrzovací dialog
(„Přepsat odkazy v 3 poznámkách?“).

```json
{"from":"Úvod.md","to":"Projekty/Úvod.md","changedNotes":["denik.md","Projekty/plán.md"],"ambiguous":[]}
```

`ambiguous` jsou odkazy, které by po přesunu mohly vést jinam (stejné jméno jinde).

Rust: `notes::plan_rename`. Jádro: `samar_index::plan_rename`. Chyby: `not_found`, `index`.

#### 14. `renameEntry(handle, from, to, updateLinks: Boolean): String` → `RenameResult`

Přejmenuje nebo přesune soubor či složku. S `updateLinks` přepíše odkazy v ostatních
poznámkách. Otevřená sezení přesune na novou cestu a pak srovná index.

```json
{"updated":["denik.md","Projekty/plán.md"]}
```

Poznámky v `updated` (a přejmenovanou poznámku) má aplikace načíst znovu, pokud jsou
otevřené. Historie verzí (`.samar/history`) se přesune s poznámkou i s celou složkou jako na
desktopu (`samar_core::history::move_history`; chyba historie přejmenování nevrací).

Rust: `notes::rename`. Jádro: `samar_index::rename_with_links`, `Vault::rename`,
`Index::sync`. Chyby: `not_found`, `already_exists`, `invalid_argument` (složka do sebe),
`outside_vault`, `io`, `index`.

#### 15. `trashEntry(handle, path)`

Přesune soubor nebo složku do koše vaultu (`.samar/trash`). Zahodí jejich sezení a srovná
index. Rust: `notes::trash`. Jádro: `Vault::trash`. Chyby: `not_found`, `io`.

### Hledání

#### 16. `quickSwitch(handle, query, limit: Int): String` → `SwitchHit[]`

Rychlé přepínání: fuzzy hledání v cestách poznámek, nejlepší první. Prázdný dotaz vrátí `[]`.
`positions` jsou indexy nalezených znaků v `path` (UTF-16) pro zvýraznění.

```json
[{"path":"Projekty/Úvod.md","title":"Úvod","score":118,"positions":[9,10,11,12]}]
```

Rust: `search::quick_switch`. Jádro: `samar_core::rank`, `Vault::list_notes`. Chyby:
`invalid_argument` (záporný limit).

#### 17. `search(handle, query, limit: Int): String` → `SearchHit[]`

Fulltext (SQLite FTS5). Hledaná slova jsou ve `snippet` v `[hranatých závorkách]`.

```json
[{"path":"denik.md","title":"denik","snippet":"… schůzka k [projektu] v pátek …"}]
```

Poznámky, které na disku už nejsou (smazané mimo aplikaci, index je ještě nesrovnal), se
nevrací a z indexu se rovnou odstraní.

Rust: `search::search`. Jádro: `Index::search`. Chyby: `index`, `invalid_argument`.

### Editor

#### 18. `highlight(text): String` → `HighlightResult`

Zvýraznění syntaxe celé poznámky stejnou logikou jako na desktopu. Volá se na
`Dispatchers.Default`, po úpravě s krátkým zpožděním (debounce). Všechny pozice jsou v celém
textu (UTF-16), ne v řádku.

```json
{
  "spans": [
    {"start":0,"end":2,"style":"marker","bold":false,"italic":false},
    {"start":2,"end":6,"style":"heading","bold":true,"italic":false},
    {"start":20,"end":28,"style":"link","bold":false,"italic":false},
    {"start":30,"end":36,"style":"text","bold":true,"italic":false}
  ],
  "fills": [{"start":40,"end":47,"color":null}],
  "tints": [{"start":50,"end":55,"color":"#ff5582a6"}],
  "tags": [{"start":60,"end":68,"name":"projekt"}],
  "math": [{"start":70,"end":77,"latex":"E=mc^2"}],
  "lines": [
    {"line":0,"heading":1,"task":null,"block":null,"callout":null,"codeLanguage":null},
    {"line":4,"heading":null,"task":{"start":82,"end":85,"status":"x","checked":true},"block":null,"callout":null,"codeLanguage":null},
    {"line":6,"heading":null,"task":null,"block":"fence-open","callout":null,"codeLanguage":"rust"}
  ],
  "blocks": [{"kind":"mermaid","startLine":10,"endLine":14,"source":"graph TD\n  A-->B"}]
}
```

- `spans[].style`: `text` (obyčejný text, který je jen tučný nebo kurzívou), `marker`
  (syntaktické znaky, kreslit tlumeně), `heading`, `quote`, `code`, `link`, `tag`,
  `highlight`, `comment`, `strike`, `frontmatter`, `footnote`, `task-meta` (data a priority
  úkolu) a pro kód v blocích `token-keyword`, `token-function`, `token-type`,
  `token-constant`, `token-number`, `token-string`, `token-comment`, `token-operator`,
  `token-property`, `token-variable`. Neznámý styl se kreslí jako text. Úseky se nepřekrývají
  a jdou vzestupně. Text mimo úseky je obyčejný.
- `fills`: podbarvení (`==zvýraznění==`, Highlightr). `color` je `#RRGGBBAA`, nebo `null` pro
  výchozí barvu zvýraznění tématu. `tints`: barva textu (`<span style="color:…">`).
- `tags`: tagy pro barvy podle `[tags]` v `theme.toml`.
- `math`: řádkové vzorce `$…$` (k vykreslení přes `renderMath`).
- `lines`: jen řádky s něčím zvláštním. `heading` je úroveň 1–6. `block` je `rule`,
  `fence-open`, `code`, `fence-close`, `frontmatter-start`, `frontmatter`, `frontmatter-end`,
  `callout-header` nebo `callout-body`. `callout` je typ calloutu (`note`, `warning`…).
- `blocks`: bloky k vykreslení jako obrázek (`kind` = `mermaid` nebo `math`, řádky včetně
  ohrad, `source` bez ohrad). Ohrazené bloky ```` ```mermaid ````, ```` ```math ```` a bloky
  matematiky `$$` (řádek `$$`, obsah, řádek `$$`; řádek `$$` má v `lines` `block: "fence-open"`
  a `codeLanguage: "math"`, jako na desktopu). Neuzavřený blok na konci textu se nehlásí.

Rust: `editor::highlight`. Jádro: `samar_md::analyze_line` (stav mezi řádky `State`, tokeny
kódu `Token`/`Class`). Chyby: žádné.

#### 19. `completionAt(text, cursor: Int): String` → `Completion | null`

Co se u kurzoru doplňuje: odkaz `[[dotaz`, nadpis `[[poznámka#dotaz`, blok
`[[poznámka#^dotaz` nebo tag `#dotaz`. Vybraný návrh nahradí `replaceStart..replaceEnd`.

```json
{"kind":"note","note":"","query":"úv","replaceStart":12,"replaceEnd":14}
{"kind":"heading","note":"Úvod","query":"cí","replaceStart":17,"replaceEnd":19}
{"kind":"tag","note":"","query":"proj","replaceStart":30,"replaceEnd":34}
```

Návrhy pro `note` dá `suggestLinks`, pro `tag` dá `suggestTags`. Pro `heading` a `block`
zatím žádná funkce není: editor je vezme z nadpisů cílové poznámky (`readNote` +
`highlight`, `lines[].heading`). Funkce `headingsOf` může přibýt jako kompatibilní změna.

Rust: `editor::completion_at`. Jádro: `samar_md::completion_at`. Chyby: `invalid_argument`
(záporný kurzor).

#### 20. `suggestLinks(handle, query, limit): String` → `LinkSuggestion[]`

Cíle pro `[[dotaz`: poznámky a jejich aliasy, nejlepší první. `link` je nejkratší jednoznačný
cíl odkazu. U aliasu se vloží `[[link|alias]]`.

```json
[{"path":"Projekty/Úvod.md","title":"Úvod","link":"Úvod","alias":null},
 {"path":"Projekty/Plán.md","title":"Plán","link":"Plán","alias":"Plán 2026"}]
```

Rust: `links::suggest_links`. Jádro: `Index::suggest_notes`.

#### 21. `suggestTags(handle, query, limit): String` → `TagCount[]`

Tagy pro `#dotaz`. Prázdný dotaz vrátí nejpoužívanější tagy. `files` je počet poznámek.

```json
[{"name":"projekt","files":12},{"name":"projekt/samar","files":3}]
```

Rust: `links::suggest_tags`. Jádro: `Index::tags`, `samar_core::rank`.

#### 22. `linkAt(handle, path, text, cursor): String` → `LinkTarget | null`

Odkaz pod kurzorem v textu poznámky `path` a kam vede (klepnutí na odkaz). `resolved` je cesta
cíle ve vaultu, nebo `null`, když cíl neexistuje (nabídnout založení) nebo je odkaz vnější
(`external`, otevřít v prohlížeči).

```json
{"kind":"wiki","target":"Úvod","heading":"Cíle","block":null,"alias":null,
 "start":12,"end":26,"resolved":"Projekty/Úvod.md","external":false}
```

`kind`: `wiki`, `embed`, `markdown`.

Rust: `links::link_at`. Jádro: `samar_md::parse`, `samar_md::link_at`,
`samar_md::is_external`, `Index::resolve_link_from`.

### Odkazy, tagy, vlastnosti

#### 23. `backlinks(handle, path): String` → `Backlink[]`

Poznámky, které odkazují na `path`, s řádkem a úryvkem.

```json
[{"path":"denik.md","kind":"wiki","line":4,"snippet":"Viz [[Úvod#Cíle]].","heading":"Cíle","block":null}]
```

Rust: `links::backlinks`. Jádro: `Index::backlinks`, čtení zdrojových souborů pro úryvek.

#### 24. `outgoingLinks(handle, path): String` → `OutgoingLink[]`

Odkazy z poznámky `path`. `resolved` je `null` u neexistujícího cíle. `attachment` je `true`,
když odkaz vede na přílohu (obrázek, PDF).

```json
[{"kind":"embed","target":"obr.png","heading":null,"block":null,"alias":null,"resolved":"obr.png","attachment":true}]
```

Rust: `links::outgoing`. Jádro: `Index::outgoing`.

#### 25. `tags(handle): String` → `TagCount[]`

Všechny tagy vaultu s počty poznámek, abecedně (vnořené `a/b` jako samostatné položky).
Rust: `links::tags`. Jádro: `Index::tags`.

#### 26. `notesWithTag(handle, tag): String` → `string[]`

Poznámky s tagem `tag` včetně vnořených (`projekt` najde i `projekt/samar`).
Rust: `links::notes_with_tag`. Jádro: `Index::files_with_tag_tree`.

#### 27. `properties(text): String` → `PropertiesResult`

Vlastnosti z frontmatteru YAML. `valid = false` znamená, že frontmatter má chybu YAML a
vlastnosti nejde upravovat (ukázat jako text). Bez frontmatteru: `{"valid":true,"entries":[]}`.

```json
{"valid":true,"entries":[
  {"key":"title","kind":"text","text":"Úvod","list":[],"checked":null},
  {"key":"tags","kind":"list","text":"projekt, samar","list":["projekt","samar"],"checked":null},
  {"key":"hotovo","kind":"checkbox","text":"false","list":[],"checked":false},
  {"key":"datum","kind":"date","text":"2026-12-17","list":[],"checked":null}
]}
```

`kind`: `text`, `number`, `date`, `list`, `checkbox`.

Rust: `editor::properties`. Jádro: `samar_md::property_entries`. Chyby: žádné.

#### 28. `setProperty(text, key, kind, input: String?): String` → `TextEdit | null`

Nastaví vlastnost `key` typu `kind` z textu pole `input` (u seznamu jsou položky oddělené
čárkou, u zaškrtávátka `true`/`false`). `input = null` vlastnost odebere. Vrátí úpravu textu,
nebo `null`, když se nic nemění. Frontmatter případně založí.

```json
{"start":0,"end":0,"text":"---\ntitle: Úvod\n---\n","selectionStart":20,"selectionEnd":20}
```

**`TextEdit`** (společný tvar): nahradit `start..end` původního textu řetězcem `text`, pak
nastavit výběr `selectionStart..selectionEnd`. Výběr se počítá v textu **po** úpravě.

Rust: `editor::set_property`, `editor::edit_dto`. Jádro: `samar_md::set_property`,
`samar_md::remove_property`, `PropertyValue::from_input`. Chyby: `invalid_argument` (neznámý
typ, neplatná hodnota, např. „abc“ jako číslo).

### Úkoly

#### 29. `toggleTask(handle, text, line: Int, today): String` → `TextEdit | null`

Přepne úkol na řádku `line` textu z editoru podle nastavení vaultu. Doplní datum dokončení
(`✅ 2026-12-17`), u opakovaného úkolu vloží další výskyt. Vrátí úpravu, nebo `null`, když na
řádku není úkol. Soubor neukládá, to udělá editor.

Rust: `tasks::toggle_task`. Jádro: `samar_md::toggle_task` (`TaskStatuses`,
`ToggleOptions` z `[tasks]`). Chyby: `invalid_argument` (špatné datum, záporný řádek).

#### 30. `toggleTaskInFile(handle, path, line, expectedText, today)`

Přepne úkol přímo v souboru (z obrazovky Úkoly a z výsledků dotazů). `expectedText` je
`Task.text` z indexu. Když se řádek mezitím změnil, vrátí `changed` a nic nezapíše. Po zápisu
aktualizuje index. Otevřenou poznámku `path` má aplikace načíst znovu.

Rust: `tasks::toggle_task_in_file`. Jádro: `TextFormat`, `samar_md::toggle_task`,
`samar_core::write_atomic`, `Index::update_file`. Chyby: `changed`, `not_found`, `io`.

#### 31. `runTaskQuery(handle, source, notePath: String?, today): String` → `TaskQueryResult`

Vyhodnotí dotaz úkolů (syntaxe bloku ```` ```tasks ````, jako plugin Tasks). `notePath` je
poznámka s dotazem (pro `this file`, `{{query.file.path}}`), nebo `null`. Obrazovka Úkoly
posílá vlastní dotaz, např. `"not done\ngroup by filename\nsort by due"`.

```json
{
  "groups": [{"names":["denik"],"tasks":[{
    "path":"denik.md","line":4,"depth":0,"parent":null,"status":" ","statusKind":"todo",
    "title":"Zavolat","text":"- [ ] Zavolat 📅 2026-12-18","display":"Zavolat 📅 2026-12-18",
    "due":"2026-12-18","scheduled":null,"start":null,"created":null,"done":null,
    "cancelled":null,"priority":null,"recurrence":null,"recurrenceText":null,"id":null,
    "dependsOn":[],"heading":null}]}],
  "total": 1,
  "errors": [],
  "explain": [],
  "hideBacklink": false,
  "hideCount": false,
  "short": false
}
```

`priority`: 0 je nejnižší, 4 nejvyšší, `null` normální. `recurrenceText` je pravidlo opakování
česky (`every 2 weeks on Monday` → „každé 2 týdny v pondělí“), `null` bez opakování nebo
u pravidla, které jádro nezná (aplikace pak ukáže `recurrence`). `errors` jsou chyby dotazu
(výsledek je pak prázdný). `explain` je vysvětlení dotazu (`explain`).

Rust: `tasks::run_query`. Jádro: `samar_query::TaskQuery::parse`/`run`, `Index::tasks`.
Chyby: `invalid_argument` (datum), `index`.

### Denní poznámky a šablony

#### 32. `periodicNote(handle, period, date): String` → `PeriodicNote`

Cesta poznámky období `period` (`day`, `week`, `month`), do kterého patří `date`, podle
nastavení `[daily]`. Vrátí, zda poznámka existuje, a jaká šablona k ní patří. Neexistující
poznámku aplikace založí (`createNote`) a vyplní (`renderTemplate`).

```json
{"path":"Deník/2026-12-17.md","exists":false,"template":"Den"}
```

Rust: `templates::periodic_note`. Jádro: `samar_core::Period::start`,
`samar_template::periodic_path`, `VaultConfig::periodic` (sekce `[daily-notes]`, `[weekly-notes]`,
`[monthly-notes]`). Chyby: `invalid_argument` (období, datum).

#### 33. `periodicMonth(handle, month): String` → `CalendarMonth`

Pro kalendář měsíce `YYYY-MM`: dny s denní poznámkou, pondělí týdnů s týdenní poznámkou a zda
existuje měsíční poznámka.

```json
{"days":["2026-12-01","2026-12-17"],"weeks":["2026-11-30","2026-12-14"],"month":true}
```

Dny a týdny se berou z mřížky kalendáře jako na desktopu: 6 týdnů od pondělí týdne s prvním
dnem měsíce, takže `days` může obsahovat i okrajové dny sousedního měsíce. Vzestupně.

Rust: `templates::periodic_month`. Chyby: `invalid_argument` (měsíc není `YYYY-MM`).

#### 34. `listTemplates(handle): String` → `string[]`

Jména šablon ze složky šablon (`[templates] folder`), bez `.md`, abecedně:
`["Den","Projekt","Schůzka"]`. Šablony v podsložkách mají cestu (`práce/Projekt`). Symbolické
odkazy se přeskakují. Rust: `templates::list_templates`. Jádro: `samar_core::template_names`.

#### 35. `templateQuestions(handle, name): String` → `TemplateQuestion[]`

Otázky šablony (`tp.system.prompt`, `tp.system.suggester`), které musí aplikace položit před
vyplněním. Bez otázek vrátí `[]`.

```json
[{"type":"prompt","key":"Název projektu","label":"Název projektu","options":[]},
 {"type":"select","key":"stav","label":"Stav","options":["nový","běží","hotovo"]}]
```

U `select` je `key` celý obsah značky (`nový|běží|hotovo`) a `label` je „Vyber“ jako na
desktopu (značka nemá vlastní text otázky).

Rust: `templates::template_questions`. Jádro: `samar_core::read_template`,
`samar_template::questions`, `Question::key`. Chyby: `not_found` (šablona neexistuje),
`template` (symbolický odkaz, vede mimo vault), `outside_vault`.

#### 36. `renderTemplate(handle, name, notePath, now, answersJson): String` → `RenderedTemplate`

Vyplní šablonu `name` pro poznámku `notePath`. `answersJson` je objekt klíč → odpověď
(`{"stav":"běží"}`), `now` je místní čas. `cursor` říká, kam postavit kurzor (`tp.file.cursor`,
UTF-16 v `text`), nebo `null`. `errors` jsou chyby jednotlivých výrazů (šablona se vyplní
i tak).

```json
{"text":"# Projekt\n\nStav: běží\n","cursor":11,"errors":[]}
```

Vložení do poznámky dělá editor: vloží `text` na kurzor, nebo do prázdné nové poznámky.

Chybějící odpověď dá prázdný text, u `select` první možnost. Skripty `{{js: … }}` běží
v QuickJS (feature `js` crate `samar-ffi`, výchozí). Sestavení bez ní dá u každého skriptu
chybu v `errors`.

Rust: `templates::render_template`. Jádro: `samar_template::render` (`Context { path, now }`).
Chyby: `not_found`, `template`, `invalid_argument` (čas, JSON odpovědí).

### Nastavení

Schéma voleb pro mobil (které volby, popisky, typy) je v Kotlinu (balík E). Jádro čte
a zapisuje syrové klíče `config.toml` a hlídá platnost, stejně jako desktop (ADR 0010, 0025);
význam voleb, které aplikace používá, vyhodnocuje samo (funkce 42–44).

#### 37. `readConfig(handle, scope): String` → objekt

Vrstva nastavení jako JSON objekt (TOML převedený na JSON, tabulky jsou vnořené objekty).
`scope`: `vault` (`.samar/config.toml` ve vaultu), `global` (`globalConfig` z `openVault`),
`merged` (výsledné hodnoty po složení vrstev).

```json
{"tasks":{"done-date":true,"statuses":[]},"sync":{"url":"https://git.example.ts.net/dav/","user":"User"}}
```

Rust: `settings::read_config`. Jádro: `settings::Layers`, `toml::Table` → `serde_json`.
Chyby: `invalid_argument` (neznámá vrstva).

#### 38. `writeSetting(handle, scope, key, valueJson): String` → `string[]`

Zapíše volbu `key` (tečkami oddělená cesta, např. `tasks.done-date`) do vrstvy `vault` nebo
`global`. `valueJson` je `true`/`false`, celé číslo, `"text"` nebo `null` (volbu odebrat,
použije se výchozí hodnota). Zápis zachová komentáře a formát souboru. Potom jádro nastavení
přenačte a vrátí varování (`[]` = v pořádku).

Hesla synchronizace se sem **nezapisují**, drží je Kotlin v Android Keystore (balík E).

Rust: `settings::write_setting`, `VaultState::reload_config`. Jádro:
`samar_core::settings::write_value`. Chyby: `invalid_argument` (vrstva `merged`, typ hodnoty),
`config`, `io`.

Následující tři funkce vyhodnocují volby stejně jako desktop (`samar_core::VaultConfig`), aby
Kotlin neopakoval meze, výchozí hodnoty ani převzetí nastavení z Obsidianu. Čtou sloučené
nastavení (vault má přednost před globální vrstvou), po `writeSetting` platí hned.

#### 42. `editorOptions(handle): String` → `EditorOptions`

```json
{"indent":0,"wrap":true,"autosaveDelayMs":1000}
```

`indent` = `[editor] indent` (0–8, 0 = tabulátor), `wrap` = `[editor] wrap` (výchozí `true`),
`autosaveDelayMs` = `[editor] autosave-delay` ořezané na 200–60000 ms (výchozí 1000).

Rust: `settings::editor_options`. Jádro: `VaultConfig::indent_spaces`, `wrap_lines`,
`autosave_delay`. Chyby: `invalid_handle`.

#### 43. `homepage(handle): String` → `string | null`

Domovská poznámka (`homepage`, `.md` se doplní), jen když ten soubor ve vaultu existuje; jinak
`null`. Kotlin ji otevře jednou po otevření vaultu (strom souborů), stejně jako desktop.

Rust: `settings::homepage`. Jádro: `VaultConfig::homepage_note`. Chyby: `invalid_handle`.

#### 44. `newNoteFolder(handle, current: String?): String` → `string`

Složka (cesta od kořene, `""` = kořen) pro novou poznámku nebo složku založenou z tlačítka či
nabídky, ne z nabídky konkrétní složky stromu. Podle `[new-notes] location`: `root` → `""`,
`current` → složka poznámky `current` (bez ní kořen), `folder` → `[new-notes] folder` (prázdná
nebo s `..` = kořen). Bez `location` platí `newFileLocation`/`newFileFolderPath`
z `.obsidian/app.json`. Chybějící složku založí až `createNote`/`createFolder`.

Rust: `settings::new_note_folder`. Jádro: `VaultConfig::new_note_location_in`. Chyby:
`invalid_handle`.

### Synchronizace

#### 39. `syncRun(vaultRoot, requestJson): String` → `SyncReport`

Synchronizace složky `vaultRoot` s WebDAV. Nepotřebuje handle, takže ji může pustit
WorkManager i bez otevřeného vaultu. Blokuje (síť), běží v `CoroutineWorker`. Po běhu má
aplikace u otevřeného vaultu zavolat `syncIndex` a u otevřených poznámek `checkExternal`.

Požadavek (`SyncRequest`). Hesla bere Kotlin z Keystore, URL a uživatele z nastavení `sync.*`:

```json
{
  "url": "https://git.example.ts.net/dav/projekty/",
  "user": "User",
  "password": "…",
  "allowHttp": false,
  "passphrase": null,
  "skip": [".obsidian"],
  "confirmedDeletes": [],
  "firstApproved": false,
  "dryRun": false,
  "now": "2026-12-17 08-30"
}
```

- `passphrase`: heslo šifrování (`sync.encrypt`), `null` znamená bez šifrování.
- První synchronizace s daným serverem (`is_first_run`) bez `firstApproved` proběhne jen jako
  plán (`dryRun` ve výsledku je `true`). Aplikace ukáže `plan` a po potvrzení pošle
  `firstApproved: true`.
- Hromadné mazání jádro zadrží (`heldDeletes`). Aplikace se zeptá a potvrzené cesty pošle
  v `confirmedDeletes`.

```json
{
  "dryRun": false, "firstRun": false,
  "uploaded": 2, "downloaded": 5, "merged": 1, "deletedLocal": 0, "deletedRemote": 0,
  "conflicts": ["denik (konflikt 2026-12-17 08-30).md"],
  "errors": [],
  "plan": [{"action":"upload","path":"Projekty/Úvod.md"}],
  "heldDeletes": [],
  "trashRemoved": 0
}
```

`plan[].action`: `upload`, `download`, `delete-local`, `delete-remote`, `merge`, `compare`,
`forget`.

`firstRun` je `true`, dokud s tímto úložištěm neproběhla synchronizace (i u běhu, který
plán potvrdil). `dryRun` ve výsledku je `true` při `dryRun` v požadavku nebo u prvního běhu
bez `firstApproved`.

Rust: `sync::run`. Jádro: `samar_sync::WebDav::new`, `Cipher::new`,
`engine::remote_id` (společné s desktopem), `engine::is_first_run`,
`engine::sync(root, &remote, &Options { cipher, skip, remote_id, now, confirmed_deletes,
dry_run })`. Chyby: `sync` (síť, přihlášení, špatné heslo šifrování), `invalid_argument` (JSON,
`http://` bez `allowHttp`, chybí uživatel nebo heslo, prázdná cesta), `not_found` (složka
vaultu neexistuje).

### Vykreslení

#### 40. `renderMermaid(source, themeJson: String, scale: Float): ByteArray`

PNG diagramu Mermaid v barvách tématu aplikace. `themeJson` je `DiagramTheme`
(`{"dark":true,"background":-16777216,"text":-16733696,"muted":-16746752,"accent":-16711936}`,
barvy ARGB z `Color.toArgb()`): čáry a obrysy mají barvu textu, skupiny tlumenou, výplň uzlů
barvu pozadí; `dark` vybírá tmavou nebo světlou sadu barev řad. Z palety AMOLED vyjde přesně
`Theme::amoled`. `scale` je hustota displeje (`LocalDensity.current.density`), rozsah (0, 8].
Výsledek si aplikace ukládá do cache podle `(source, téma, scale)`.

Rust: `render::mermaid`, `render::theme_of`. Jádro: `samar_render::render_png`. Chyby: `render`
(chyba syntaxe diagramu), `invalid_argument` (měřítko).

#### 41. `renderMath(latex, display: Boolean, fontSize: Float, colorArgb: Int, scale: Float): ByteArray`

PNG vzorce LaTeX. `display` je blokový vzorec (`$$`), jinak řádkový. `fontSize` je velikost
písma v bodech (sp), `colorArgb` je barva textu (`Color.toArgb()`, alfa se ignoruje), `scale`
je hustota displeje.

Rust: `render::math`. Jádro: `samar_render::render_math_png`, `MathStyle { display, size,
color }`. Chyby: `render`, `invalid_argument`.

### Koš a historie verzí

Koš je na Androidu jen `.samar/trash` (koš systému nemá), historie je `.samar/history` jako na
desktopu. Časy verzí jsou místní `YYYY-MM-DDTHH:MM:SS`, čas smazání v koši UTC s `Z`.

#### 45. `deletedItems(handle): String` → `DeletedItems`

```json
{"trash":[{"path":"a.md","deleted":"2026-12-18T09:00:00Z","isDir":false}],
 "orphans":[{"path":"b.md","versions":3,"latest":"2026-12-18T10:00:00"}]}
```

`trash` od nejnovější, `orphans` = historie poznámek, které už ve vaultu nejsou. Rust:
`maintenance::deleted_items`. Jádro: `samar_core::deleted::list`, `history::orphans`.

#### 46. `restoreTrashed(handle, path): String` → `string`

Vrátí položku koše na původní místo (obsazené = volný název „Název 1.md“) a vrátí její cestu.
Chyby: `not_found` (v koši není), `io`.

#### 47. `purgeTrashed(handle, path: String?)`

Smaže položku koše natrvalo; `null` vysype celý koš a zapomene historii všech smazaných poznámek.
Chyby: `not_found`, `io`.

#### 48. `restoreOrphan(handle, path): String` → `string`

Obnoví smazanou poznámku z poslední verze historie. Jádro: `history::restore_deleted`.

#### 49. `forgetHistory(handle, path)`

Smaže všechny verze poznámky (`history::forget`).

#### 50. `noteVersions(handle, path): String` → `NoteVersion[]`

`[{"time":"2026-12-18T10:00:00","bytes":120}]`, od nejnovější.

#### 51. `readVersion(handle, path, time): String` → `string`

Text verze. Chyby: `invalid_argument` (čas), `not_found` (verze už neexistuje).

#### 52. `recordVersion(handle, path, previous: String?, text, now): String` → `bool`

Volá se po úspěšném `saveNote`. Uloží verzi, je-li zapnutý modul `history` a od poslední verze
uplynul `[history] interval`; `previous` je text na disku před uložením (bez dřívější verze se
uloží i on, o sekundu dřív). `now` posílá Kotlin (jádro hodiny nečte). Vrací, zda vznikla verze.
Jádro: `history::record`, `VaultConfig::history`.

#### 53. `diffLines(old, new): String` → `DiffLine[]`

`[{"kind":"same","text":"a"},{"kind":"removed","text":"b"},{"kind":"added","text":"B"}]`.
Jádro: `history::diff`.

### Moduly

Seznam a závislosti vestavěných modulů jsou v `samar_core::BUILTIN_MODULES`, sdílené
s desktopem (ADR 0009). Stav je v `[modules]` nastavení vaultu, takže platí na obou.

#### 54. `modules(handle): String` → `ModuleInfo[]`

`[{"id":"calendar","name":"Kalendář","description":"…","depends":["daily-notes"],"enabled":true,
"defaultEnabled":true}]` v pořadí Nastavení. `enabled` počítá se závislostmi (vypnutá
závislost vypne i závislý modul).

#### 55. `setModule(handle, id, enabled: Boolean, force: Boolean): String` → `ModuleToggle`

`{"status":"done","changed":["calendar","daily-notes"],"dependents":[],"warnings":[]}`.
Zapnutí zapne i závislosti. Vypnutí modulu, na kterém závisí jiné zapnuté, bez `force` nic
nezmění a vrátí `"status":"needs-confirmation"` s `dependents`; s `force` je vypne také.
Neznámé id = `"unknown"`. Zápis: `samar_core::write_module`, pak znovu načtené nastavení.
Do `[modules]` se zapisují jen odchylky od výchozího stavu: modul vrácený do výchozího stavu
svůj klíč ztratí. Znovuzapnutí modulu nezapne moduly, které se vypnuly s ním (jako desktop).
Chyby: `config`.

### Čtení, osnova a export

#### 56. `readingHtml(handle, path, text, themeJson: String, colorArgb: Int, today): String` → `ReadingHtml`

`themeJson` je `DiagramTheme` jako u `renderMermaid` (barvy diagramů ve čtení).

`{"html":"<h1 data-line=\"0\">…"}`: fragment HTML pro režim čtení (styl a skript přidá
aplikace). Vlastní bloky se rozbalí jako v exportu (`toc`, `tasks` s dneškem `today`, `math`,
embedy poznámek do hloubky 3); bloky vypnutých modulů zůstanou upozorněním se zdrojem.
Klikací prvky:

- wikilink `<a class="internal-link" href="samar-wiki:<cíl>">`, odkaz do vaultu
  `samar-md:<cíl>`, tag `<a class="tag" href="samar-tag:<tag>">` (cíl zakódovaný jako v URL),
- úkol `<input type="checkbox" class="task" data-line="N">` (`N` = řádek v `text`); vlastní
  stav (`[/]`, `[-]`, `[?]`…) má navíc třídu podle stavu a znak v `data-task`:
  `<input type="checkbox" class="task task-in-progress" data-task="/" data-line="N">`
  (`task-cancelled` u `[-]`, ten je jako jediný `checked`; `task-forwarded` `>`,
  `task-scheduled` `<`, `task-question` `?`, `task-important` `!`, `task-quote` `"`,
  ostatní `task-custom`),
- nadpis `<hN data-line="N">` (skok z osnovy).

Syrové HTML z poznámky projde jen v bezpečné podmnožině (`<mark>`, `<span>`, `<kbd>`, `<sub>`,
`<sup>`, `<br>`, `<details>`, `<summary>`, `<b>`, `<i>`, `<u>`, tabulky, seznamy, `<a href>`
jen na `http(s):`/`mailto:` …); `style` jen s barvou písma a pozadí, atributy `on…` a jiné se
zahodí, ostatní značky (`<script>`, `<iframe>`, `<object>`, `<img>`) zůstanou textem. Značka
bloku `^id` na konci odstavce nebo položky se nezobrazuje. Totéž platí pro `exportHtml`.

Kód je zvýrazněný (`<span class="tok-keyword">` …, stejná pravidla jako editor), diagramy jsou
SVG (AMOLED při `dark`), vzorce PNG v barvě `colorArgb`. Rust: `reading::reading_html`.
Jádro: `samar_render::export::to_reading_html`, `expand_blocks`.

#### 57. `headings(text): String` → `NoteHeading[]`

`[{"line":3,"level":1,"text":"Úvod"}]` pro osnovu. Jádro: `samar_md::parse`.

#### 58. `exportHtml(handle, path, text, today): String` → `string`

Samostatný světlý dokument HTML s vloženými obrázky (export jako na desktopu, titulek = první
nadpis, jinak název souboru). Jádro: `export::to_html_document`.

#### 59. `exportPdf(handle, path, text, today): ByteArray`

PDF (sazba typst), bloky rozbalené jako u 58. Chyby: `render`.

### Přílohy a zmínky

#### 60. `importAttachment(handle, notePath, sourcePath, fileName): String` → `StoredAttachment`

Zkopíruje soubor `sourcePath` (dočasná kopie, kterou aplikace vytvoří ze `content://`) do
složky příloh poznámky (`[attachments] folder`) pod jménem `fileName` (bez složek; obsazené =
„jméno 1.png“). `{"path":"Přílohy/fotka.png","embed":"![[fotka.png]]"}`, tvar embedu podle
nastavení odkazů. Dočasný soubor zůstane pod původním jménem; smaže ho aplikace. Chyby:
`invalid_argument` (zdroj neexistuje), `io`, `outside_vault`.

#### 61. `unlinkedMentions(handle, path, limit: Int): String` → `Mention[]`

`[{"path":"b.md","line":5,"snippet":"…mluví o plán bez odkazu."}]`: poznámky, které název
(nebo alias) zmiňují bez odkazu. Jádro: `Index::unlinked_mentions`. Chyby: `index`.

## Obálky v Kotlinu

| Soubor | Obsah |
|---|---|
| `core/SamarCore.kt` | 61× `@JvmStatic external fun`, `CONTRACT_VERSION`, `System.loadLibrary` |
| `core/Models.kt` | datové třídy pro všechny tvary JSON (`@Serializable`) |
| `core/SamarException.kt` | `SamarException`, `ErrorCode` |
| `core/CoreJson.kt` | instance `Json`, `CoreDates` (formáty dat) |
| `core/CoreCall.kt` | `coreCall` (dispečer + sjednocení chyb), `decode` |
| `core/VaultRepository.kt` | funkce s handle jako `suspend` na `Dispatchers.IO` |
| `core/CoreTools.kt` | funkce bez vaultu (`highlight`, `properties`, `headings`, `diffLines`, vykreslení, `syncRun`) |
| `core/VaultManager.kt` | jediný otevřený vault (`StateFlow`), umístění indexu a `config.toml` |

Obrazovky `SamarCore` přímo nevolají, jen přes `VaultRepository` a `CoreTools`.
