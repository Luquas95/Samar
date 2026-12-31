package io.github.luquas95.samar.core

/**
 * Nativní funkce jádra v Rustu (`libsamar_ffi.so`, crate `crates/samar-ffi`).
 *
 * Přesný kontrakt je v interním dokumentu FFI; jména, parametry a pořadí tu musí sedět s exporty
 * v `crates/samar-ffi/src/exports.rs` (`Java_io_github_luquas95_samar_core_SamarCore_<jméno>`).
 *
 * Pravidla:
 * - Funkce **blokují** volající vlákno. Obrazovky je nevolají přímo, ale přes [VaultRepository]
 *   a [CoreTools] (korutiny na `Dispatchers.IO` / `Dispatchers.Default`).
 * - Výsledek je JSON (`String`) podle dokumentu FFI, PNG (`ByteArray`), handle (`Long`) nebo nic.
 * - Chyba = výjimka [SamarException] (kód + český text). Při selhání samotného JNI může přijít
 *   `RuntimeException`; obálky ji převedou na [SamarException] s kódem [ErrorCode.INTERNAL].
 * - Pozice v textu jsou v jednotkách UTF-16 (indexy `String` v Kotlinu), řádky od 0.
 * - Data a časy posílá Kotlin (`YYYY-MM-DD`, `YYYY-MM-DDTHH:MM:SS`), jádro hodiny nečte.
 */
object SamarCore {
    /** Verze kontraktu, se kterou je tento soubor napsaný; musí se rovnat `version().contract`. */
    const val CONTRACT_VERSION = 5

    init {
        System.loadLibrary("samar_ffi")
    }

    // --- Vault a index ---------------------------------------------------------------------

    /** `{"contract":4,"core":"0.1.0"}` → [VersionInfo]. */
    @JvmStatic external fun version(): String

    /** Otevře vault ve složce [root]; index v [cacheDir], globální nastavení v souboru [globalConfig]. Vrací handle. */
    @JvmStatic external fun openVault(root: String, cacheDir: String, globalConfig: String): Long

    /** Zavře vault (neznámý handle nevadí). */
    @JvmStatic external fun closeVault(handle: Long)

    /** → [VaultInfo]. */
    @JvmStatic external fun vaultInfo(handle: Long): String

    /** Srovná index s diskem ([rebuild] = sestavit znovu) → [IndexReport]. Dlouhé. */
    @JvmStatic external fun syncIndex(handle: Long, rebuild: Boolean): String

    /** [expandedJson] = JSON pole rozbalených složek, [sort] = `name-asc` | `name-desc` | `modified` → `List<TreeEntry>`. */
    @JvmStatic external fun tree(handle: Long, expandedJson: String, sort: String): String

    /** → `List<String>` všech složek. */
    @JvmStatic external fun listFolders(handle: Long): String

    // --- Poznámky a soubory ----------------------------------------------------------------

    /** → [NoteContent]. */
    @JvmStatic external fun readNote(handle: Long, path: String): String

    /** → [SaveResult] (konflikt není výjimka). */
    @JvmStatic external fun saveNote(handle: Long, path: String, text: String, overwrite: Boolean): String

    /** → JSON řetězec `"unchanged"` | `"modified"` | `"deleted"` ([ExternalState]). */
    @JvmStatic external fun checkExternal(handle: Long, path: String): String

    /** → [CreatedNote]. */
    @JvmStatic external fun createNote(handle: Long, path: String): String

    @JvmStatic external fun createFolder(handle: Long, path: String)

    /** → [RenamePlan]. Na disku nic nemění. */
    @JvmStatic external fun planRename(handle: Long, from: String, to: String): String

    /** → [RenameResult]. */
    @JvmStatic external fun renameEntry(handle: Long, from: String, to: String, updateLinks: Boolean): String

    /** Smaže podle `files.delete-to`: do koše ve vaultu, nebo při `direct` přímo, bez koše. */
    @JvmStatic external fun trashEntry(handle: Long, path: String)

    /** → `Boolean`: maže se přímo, bez koše Samaru (`files.delete-to = "direct"`)? */
    @JvmStatic external fun deletesDirectly(handle: Long): String

    // --- Hledání ---------------------------------------------------------------------------

    /** → `List<SwitchHit>`. */
    @JvmStatic external fun quickSwitch(handle: Long, query: String, limit: Int): String

    /** → `List<SearchHit>`. */
    @JvmStatic external fun search(handle: Long, query: String, limit: Int): String

    // --- Editor ----------------------------------------------------------------------------

    /** → [HighlightResult]. Bez vaultu. */
    @JvmStatic external fun highlight(text: String): String

    /** → [Completion] nebo `null`. Bez vaultu. */
    @JvmStatic external fun completionAt(text: String, cursor: Int): String

    /** → `List<LinkSuggestion>`. */
    @JvmStatic external fun suggestLinks(handle: Long, query: String, limit: Int): String

    /** → `List<TagCount>`. */
    @JvmStatic external fun suggestTags(handle: Long, query: String, limit: Int): String

    /** → [LinkTarget] nebo `null`. */
    @JvmStatic external fun linkAt(handle: Long, path: String, text: String, cursor: Int): String

    // --- Odkazy, tagy, vlastnosti -----------------------------------------------------------

    /** → `List<Backlink>`. */
    @JvmStatic external fun backlinks(handle: Long, path: String): String

    /** → `List<OutgoingLink>`. */
    @JvmStatic external fun outgoingLinks(handle: Long, path: String): String

    /** → `List<TagCount>`. */
    @JvmStatic external fun tags(handle: Long): String

    /** → `List<String>`. */
    @JvmStatic external fun notesWithTag(handle: Long, tag: String): String

    /** → [PropertiesResult]. Bez vaultu. */
    @JvmStatic external fun properties(text: String): String

    /** [input] `null` = odebrat → [TextEdit] nebo `null`. Bez vaultu. */
    @JvmStatic external fun setProperty(text: String, key: String, kind: String, input: String?): String

    // --- Úkoly -----------------------------------------------------------------------------

    /** → [TextEdit] nebo `null` (na řádku není úkol). */
    @JvmStatic external fun toggleTask(handle: Long, text: String, line: Int, today: String): String

    @JvmStatic external fun toggleTaskInFile(handle: Long, path: String, line: Int, expectedText: String, today: String)

    /** → [TaskQueryResult]. */
    @JvmStatic external fun runTaskQuery(handle: Long, source: String, notePath: String?, today: String): String

    // --- Denní poznámky a šablony -----------------------------------------------------------

    /** [period] = `day` | `week` | `month` → [PeriodicNote]. */
    @JvmStatic external fun periodicNote(handle: Long, period: String, date: String): String

    /** [month] = `YYYY-MM` → [CalendarMonth]. */
    @JvmStatic external fun periodicMonth(handle: Long, month: String): String

    /** → `List<String>`. */
    @JvmStatic external fun listTemplates(handle: Long): String

    /** → `List<TemplateQuestion>`. */
    @JvmStatic external fun templateQuestions(handle: Long, name: String): String

    /** [answersJson] = JSON objekt klíč → odpověď → [RenderedTemplate]. */
    @JvmStatic external fun renderTemplate(
        handle: Long,
        name: String,
        notePath: String,
        now: String,
        answersJson: String,
    ): String

    // --- Nastavení -------------------------------------------------------------------------

    /** [scope] = `vault` | `global` | `merged` → JSON objekt (TOML jako JSON). */
    @JvmStatic external fun readConfig(handle: Long, scope: String): String

    /** [scope] = `vault` | `global`, [valueJson] = `true` | `5` | `"text"` | `null` → `List<String>` varování. */
    @JvmStatic external fun writeSetting(handle: Long, scope: String, key: String, valueJson: String): String

    /** → [EditorOptions] (odsazení, zalamování, prodleva uložení; meze jako na desktopu). */
    @JvmStatic external fun editorOptions(handle: Long): String

    /** → [SettingsSchema]: oddíly a volby sdílené s počítačem s platnými hodnotami (kontrakt 3). */
    @JvmStatic external fun settingsSchema(handle: Long): String

    /** → `String?` (JSON): domovská poznámka, jen když existuje; jinak `null`. */
    @JvmStatic external fun homepage(handle: Long): String

    /** [current] = aktivní poznámka nebo `null` → `String` (JSON): složka pro novou poznámku, `""` = kořen. */
    @JvmStatic external fun newNoteFolder(handle: Long, current: String?): String

    // --- Synchronizace ----------------------------------------------------------------------

    /** [requestJson] = [SyncRequest] → [SyncReport]. Bez handle, dlouhé (síť). */
    @JvmStatic external fun syncRun(vaultRoot: String, requestJson: String): String

    // --- Úkoly v kalendáři (CalDAV) ---------------------------------------------------------

    /**
     * Synchronizace úkolů vaultu [vaultRoot] s kalendářem; [globalConfig] = cesta ke globálnímu
     * `config.toml` aplikace, [requestJson] = [CalDavRequest] → [CalDavReport]. Bez handle,
     * dlouhé (síť). První běh s kalendářem je jen plán, dokud nepřijde `firstApproved`.
     */
    @JvmStatic external fun caldavRun(vaultRoot: String, globalConfig: String, requestJson: String): String

    /** [loginJson] = [CalDavLogin] → `List<CalDavCollection>`: kalendáře pro úkoly v celém účtu. Síť. */
    @JvmStatic external fun caldavDiscover(loginJson: String): String

    /** [loginJson] = [CalDavLogin] → [CalDavCheck]: ověření adresy a přihlášení. Síť. */
    @JvmStatic external fun caldavCheck(loginJson: String): String

    /** → [CalDavEarlier] nebo `null`: poslední běh a čekající mazání podle stavového souboru vaultu. */
    @JvmStatic external fun caldavEarlier(vaultRoot: String): String

    // --- Vykreslení ------------------------------------------------------------------------

    /** PNG diagramu Mermaid; [themeJson] = [DiagramTheme] (barvy tématu aplikace). */
    @JvmStatic external fun renderMermaid(source: String, themeJson: String, scale: Float): ByteArray

    /** PNG vzorce LaTeX; [colorArgb] = `Color.toArgb()`. */
    @JvmStatic external fun renderMath(
        latex: String,
        display: Boolean,
        fontSize: Float,
        colorArgb: Int,
        scale: Float,
    ): ByteArray

    // --- Koš a historie verzí (45–53) -------------------------------------------------------

    /** → [DeletedItems]: koš vaultu (`.samar/trash`) a historie smazaných poznámek. */
    @JvmStatic external fun deletedItems(handle: Long): String

    /** Obnoví položku koše [path] (původní cesta) → `String` (JSON): cesta obnovené položky. */
    @JvmStatic external fun restoreTrashed(handle: Long, path: String): String

    /** Smaže položku koše natrvalo; [path] `null` = vysypat celý koš i historii smazaných poznámek. */
    @JvmStatic external fun purgeTrashed(handle: Long, path: String?)

    /** Obnoví smazanou poznámku [path] z poslední verze historie → `String` (JSON): cesta. */
    @JvmStatic external fun restoreOrphan(handle: Long, path: String): String

    /** Smaže celou historii poznámky [path]. */
    @JvmStatic external fun forgetHistory(handle: Long, path: String)

    /** → `List<NoteVersion>` od nejnovější. */
    @JvmStatic external fun noteVersions(handle: Long, path: String): String

    /** [time] = `NoteVersion.time` → `String` (JSON): text verze. */
    @JvmStatic external fun readVersion(handle: Long, path: String, time: String): String

    /**
     * Uloží verzi [text] poznámky [path] do historie (modul `history`, interval `[history]`);
     * [previous] = text na disku před uložením, [now] = `YYYY-MM-DDTHH:MM:SS` → `Boolean` (JSON).
     */
    @JvmStatic external fun recordVersion(handle: Long, path: String, previous: String?, text: String, now: String): String

    /** Řádkový rozdíl → `List<DiffLine>`. Bez vaultu. */
    @JvmStatic external fun diffLines(old: String, new: String): String

    // --- Moduly (54–55) ---------------------------------------------------------------------

    /** → `List<ModuleInfo>` všech vestavěných modulů se stavem podle `[modules]`. */
    @JvmStatic external fun modules(handle: Long): String

    /** Zapne nebo vypne modul (zápis do `[modules]` vaultu) → [ModuleToggleResult]. */
    @JvmStatic external fun setModule(handle: Long, id: String, enabled: Boolean, force: Boolean): String

    // --- Čtení, osnova, export (56–59) ------------------------------------------------------

    /**
     * Poznámka jako HTML pro režim čtení → [ReadingHtml]; [themeJson] = [DiagramTheme] (barvy
     * diagramů), [colorArgb] = barva textu tématu, [today] = `YYYY-MM-DD` pro bloky `tasks`.
     */
    @JvmStatic external fun readingHtml(handle: Long, path: String, text: String, themeJson: String, colorArgb: Int, today: String): String

    /** → `List<NoteHeading>` (osnova). Bez vaultu. */
    @JvmStatic external fun headings(text: String): String

    /** Celý dokument HTML pro export a sdílení → `String` (JSON); [today] = `YYYY-MM-DD` pro bloky `tasks`. */
    @JvmStatic external fun exportHtml(handle: Long, path: String, text: String, today: String): String

    /** PDF poznámky → bajty PDF; [today] jako u [exportHtml]. */
    @JvmStatic external fun exportPdf(handle: Long, path: String, text: String, today: String): ByteArray

    // --- Přílohy a zmínky (60–61) -----------------------------------------------------------

    /**
     * Zkopíruje soubor [sourcePath] (dočasná kopie v cache aplikace) do složky příloh poznámky
     * [notePath] pod jménem [fileName] → [StoredAttachment] (cesta a text embedu).
     */
    @JvmStatic external fun importAttachment(handle: Long, notePath: String, sourcePath: String, fileName: String): String

    /** → `List<Mention>`: nepropojené zmínky poznámky [path]. */
    @JvmStatic external fun unlinkedMentions(handle: Long, path: String, limit: Int): String

    // --- Plocha Domů (63–69, kontrakt 4) ----------------------------------------------------

    /** Plocha [name] (`home`) → [Dashboard]; bez souboru výchozí, poškozený soubor `corrupt`. */
    @JvmStatic external fun dashboardRead(handle: Long, name: String): String

    /**
     * Úprava plochy [name] podle [opJson] ([DashboardOp]) → [Dashboard]. S [save] se zapíše
     * do souboru (poškozený se nejdřív odloží), bez něj je to náhled během tažení.
     */
    @JvmStatic external fun dashboardEdit(handle: Long, name: String, opJson: String, save: Boolean): String

    /** → `List<RecentNote>` podle poslední úpravy (nejvýš 200). */
    @JvmStatic external fun recentNotes(handle: Long, limit: Int): String

    /** Úryvek poznámky [note] (`.md` lze vynechat) nebo oddílu [heading] → [NoteExcerpt] nebo `null`. */
    @JvmStatic external fun noteExcerpt(handle: Long, note: String, heading: String?): String

    /** [index]. blok kódu (od 1) poznámky [note] → [CodeBlock] nebo `null`. */
    @JvmStatic external fun noteBlock(handle: Long, note: String, index: Int): String

    /** Rychlý zápis: připíše [text] na konec poznámky [path] (chybějící založí) → cesta (JSON). */
    @JvmStatic external fun appendToNote(handle: Long, path: String, text: String): String

    /** → [StartupPage]: co otevřít po otevření vaultu („Při spuštění otevřít“). */
    @JvmStatic external fun startupPage(handle: Long): String

    // --- Widget Graf (kontrakt 5) -----------------------------------------------------------

    /**
     * Okolí poznámky [center] (`.md` lze vynechat, `""` = naposledy upravená) do hloubky [depth]
     * (1–3) → [LocalGraph] s hotovým rozmístěním uzlů (−1..1), nejvýš 150 uzlů.
     */
    @JvmStatic external fun localGraph(handle: Long, center: String, depth: Int): String
}
