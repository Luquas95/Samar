package io.github.luquas95.samar.core

import java.io.Closeable
import java.io.File
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.YearMonth
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.Dispatchers
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject

/**
 * Otevřený vault: tenká korutinová obálka nad [SamarCore] s handle. Všechny funkce jsou
 * `suspend`, běží na `Dispatchers.IO` a chybu hlásí výjimkou [SamarException].
 *
 * Obrazovky vault neotevírají samy, berou ho z [VaultManager.current]. Po [close] (zavření nebo
 * výměna vaultu) hlásí každé volání [ErrorCode.INVALID_HANDLE].
 *
 * Pozice v textu ([cursor], [TextEdit]) jsou indexy `String` (UTF-16), řádky od 0.
 */
class VaultRepository private constructor(
    private val handle: Long,
    /** Složka vaultu (skutečná cesta ve sdíleném úložišti). */
    val root: String,
) : Closeable {
    private val closed = AtomicBoolean(false)

    private suspend fun <T> io(block: () -> T): T = coreCall(Dispatchers.IO, block)

    // --- Vault a index ---------------------------------------------------------------------

    suspend fun info(): VaultInfo = io { decode(SamarCore.vaultInfo(handle)) }

    /** Srovná index s diskem (po startu, po synchronizaci, po návratu do aplikace). */
    suspend fun syncIndex(rebuild: Boolean = false): IndexReport = io { decode(SamarCore.syncIndex(handle, rebuild)) }

    suspend fun tree(expanded: Set<String>, sort: TreeSort = TreeSort.NAME_ASC): List<TreeEntry> =
        io {
            val json = CoreJson.encodeToString(ListSerializer(String.serializer()), expanded.toList())
            decode(SamarCore.tree(handle, json, sort.wire))
        }

    suspend fun listFolders(): List<String> = io { decode(SamarCore.listFolders(handle)) }

    // --- Poznámky a soubory ----------------------------------------------------------------

    /** Přečte poznámku; jádro si pamatuje obsah a při uložení pozná změnu z jiného programu. */
    suspend fun readNote(path: String): NoteContent = io { decode(SamarCore.readNote(handle, path)) }

    /** Uloží text; bez [overwrite] vrátí při cizí změně `saved = false` a druh konfliktu. */
    suspend fun saveNote(path: String, text: String, overwrite: Boolean = false): SaveResult =
        io { decode(SamarCore.saveNote(handle, path, text, overwrite)) }

    suspend fun checkExternal(path: String): ExternalState = io { decode(SamarCore.checkExternal(handle, path)) }

    /** Založí prázdnou poznámku ([path] končí `.md`); vrátí šablonu, která k ní patří. */
    suspend fun createNote(path: String): CreatedNote = io { decode(SamarCore.createNote(handle, path)) }

    suspend fun createFolder(path: String) = io { SamarCore.createFolder(handle, path) }

    suspend fun planRename(from: String, to: String): RenamePlan = io { decode(SamarCore.planRename(handle, from, to)) }

    /** Přejmenuje nebo přesune; poznámky ve výsledku `updated` je potřeba znovu načíst. */
    suspend fun rename(from: String, to: String, updateLinks: Boolean = true): RenameResult =
        io { decode(SamarCore.renameEntry(handle, from, to, updateLinks)) }

    /** Do koše (`.samar/trash` ve vaultu). */
    suspend fun trash(path: String) = io { SamarCore.trashEntry(handle, path) }

    /** Maže se přímo, bez koše Samaru (nejde vrátit)? */
    suspend fun deletesDirectly(): Boolean = io { decode(SamarCore.deletesDirectly(handle)) }

    // --- Hledání ---------------------------------------------------------------------------

    suspend fun quickSwitch(query: String, limit: Int = 50): List<SwitchHit> =
        io { decode(SamarCore.quickSwitch(handle, query, limit)) }

    suspend fun search(query: String, limit: Int = 50): List<SearchHit> =
        io { decode(SamarCore.search(handle, query, limit)) }

    // --- Editor ----------------------------------------------------------------------------

    suspend fun suggestLinks(query: String, limit: Int = 20): List<LinkSuggestion> =
        io { decode(SamarCore.suggestLinks(handle, query, limit)) }

    suspend fun suggestTags(query: String, limit: Int = 20): List<TagCount> =
        io { decode(SamarCore.suggestTags(handle, query, limit)) }

    /** Odkaz pod kurzorem v textu poznámky [path] a kam vede; `null` = žádný. */
    suspend fun linkAt(path: String, text: String, cursor: Int): LinkTarget? =
        io { decode(SamarCore.linkAt(handle, path, text, cursor)) }

    // --- Odkazy a tagy ---------------------------------------------------------------------

    suspend fun backlinks(path: String): List<Backlink> = io { decode(SamarCore.backlinks(handle, path)) }

    suspend fun outgoingLinks(path: String): List<OutgoingLink> = io { decode(SamarCore.outgoingLinks(handle, path)) }

    suspend fun tags(): List<TagCount> = io { decode(SamarCore.tags(handle)) }

    suspend fun notesWithTag(tag: String): List<String> = io { decode(SamarCore.notesWithTag(handle, tag)) }

    // --- Úkoly -----------------------------------------------------------------------------

    /** Přepne úkol na řádku [line] textu z editoru; `null` = na řádku není úkol. */
    suspend fun toggleTask(text: String, line: Int, today: LocalDate = LocalDate.now()): TextEdit? =
        io { decode(SamarCore.toggleTask(handle, text, line, CoreDates.date(today))) }

    /** Přepne úkol přímo v souboru; [expectedText] = [Task.text] z indexu (jinak [ErrorCode.CHANGED]). */
    suspend fun toggleTaskInFile(path: String, line: Int, expectedText: String, today: LocalDate = LocalDate.now()) =
        io { SamarCore.toggleTaskInFile(handle, path, line, expectedText, CoreDates.date(today)) }

    /** Dotaz `tasks`; obrazovka Úkoly používá např. `"not done\ngroup by filename"`. */
    suspend fun runTaskQuery(
        source: String,
        notePath: String? = null,
        today: LocalDate = LocalDate.now(),
    ): TaskQueryResult = io { decode(SamarCore.runTaskQuery(handle, source, notePath, CoreDates.date(today))) }

    // --- Denní poznámky a šablony -----------------------------------------------------------

    suspend fun periodicNote(period: Period, date: LocalDate = LocalDate.now()): PeriodicNote =
        io { decode(SamarCore.periodicNote(handle, period.wire, CoreDates.date(date))) }

    suspend fun periodicMonth(month: YearMonth): CalendarMonth =
        io { decode(SamarCore.periodicMonth(handle, CoreDates.month(month))) }

    suspend fun listTemplates(): List<String> = io { decode(SamarCore.listTemplates(handle)) }

    suspend fun templateQuestions(name: String): List<TemplateQuestion> =
        io { decode(SamarCore.templateQuestions(handle, name)) }

    /** Vyplní šablonu [name] pro poznámku [notePath]; [answers] = klíč otázky → odpověď. */
    suspend fun renderTemplate(
        name: String,
        notePath: String,
        answers: Map<String, String> = emptyMap(),
        now: LocalDateTime = LocalDateTime.now(),
    ): RenderedTemplate =
        io {
            val json = CoreJson.encodeToString(MapSerializer(String.serializer(), String.serializer()), answers)
            decode(SamarCore.renderTemplate(handle, name, notePath, CoreDates.dateTime(now), json))
        }

    // --- Nastavení -------------------------------------------------------------------------

    /** Vrstva nastavení jako JSON objekt (TOML převedený na JSON). */
    suspend fun readConfig(scope: ConfigScope = ConfigScope.MERGED): JsonObject =
        io { decode(SamarCore.readConfig(handle, scope.wire)) }

    /**
     * Zapíše volbu [key] (`tasks.done-date`) do vrstvy [scope] (VAULT/GLOBAL); [value] = JsonPrimitive
     * (bool, celé číslo, text) nebo JsonNull (odebrat). Vrátí varování po přenačtení.
     */
    suspend fun writeSetting(scope: ConfigScope, key: String, value: JsonElement): List<String> {
        if (scope == ConfigScope.MERGED) {
            throw SamarException(ErrorCode.INVALID_ARGUMENT, "Do sloučeného nastavení nejde zapisovat.")
        }
        val json = CoreJson.encodeToString(JsonElement.serializer(), value)
        return io { decode(SamarCore.writeSetting(handle, scope.wire, key, json)) }
    }

    /** Odsazení, zalamování a prodleva automatického uložení (jádro hlídá meze a výchozí hodnoty). */
    suspend fun editorOptions(): EditorOptions = io { decode(SamarCore.editorOptions(handle)) }

    /** Schéma voleb Nastavení sdílené s počítačem, s platnými hodnotami otevřeného vaultu. */
    suspend fun settingsSchema(): SettingsSchema = io { decode(SamarCore.settingsSchema(handle)) }

    /** Domovská poznámka (`homepage`), jen když existuje; `null` = žádná. */
    suspend fun homepage(): String? = io { decode<String?>(SamarCore.homepage(handle)) }

    /**
     * Složka pro novou poznámku nebo složku mimo kontextové menu stromu (`[new-notes] location`):
     * `""` = kořen. [current] = aktivní poznámka (pro volbu „Složka aktivní poznámky“).
     */
    suspend fun newNoteFolder(current: String?): String = io { decode(SamarCore.newNoteFolder(handle, current)) }

    // --- Koš a historie verzí ---------------------------------------------------------------

    /** Koš vaultu (`.samar/trash`) a historie smazaných poznámek. */
    suspend fun deletedItems(): DeletedItems = io { decode(SamarCore.deletedItems(handle)) }

    /** Obnoví položku koše na původní místo (obsazené = volné jméno); vrátí cestu obnovené položky. */
    suspend fun restoreTrashed(path: String): String = io { decode(SamarCore.restoreTrashed(handle, path)) }

    /** Smaže položku koše natrvalo; `null` = vysypat koš i historii smazaných poznámek. */
    suspend fun purgeTrashed(path: String?) = io { SamarCore.purgeTrashed(handle, path) }

    /** Obnoví smazanou poznámku z poslední verze historie; vrátí její cestu. */
    suspend fun restoreOrphan(path: String): String = io { decode(SamarCore.restoreOrphan(handle, path)) }

    suspend fun forgetHistory(path: String) = io { SamarCore.forgetHistory(handle, path) }

    /** Verze poznámky od nejnovější. */
    suspend fun noteVersions(path: String): List<NoteVersion> = io { decode(SamarCore.noteVersions(handle, path)) }

    suspend fun readVersion(path: String, time: String): String = io { decode(SamarCore.readVersion(handle, path, time)) }

    /**
     * Po uložení: verze do historie (jen se zapnutým modulem `history`, nejvýš jednou za interval
     * `[history]`). [previous] = text na disku před uložením. Vrátí, zda verze vznikla.
     */
    suspend fun recordVersion(
        path: String,
        previous: String?,
        text: String,
        now: LocalDateTime = LocalDateTime.now(),
    ): Boolean = io { decode(SamarCore.recordVersion(handle, path, previous, text, CoreDates.dateTime(now))) }

    // --- Moduly ----------------------------------------------------------------------------

    /** Všechny vestavěné moduly se stavem podle `[modules]` (výchozí stav, závislosti). */
    suspend fun modules(): List<ModuleInfo> = io { decode(SamarCore.modules(handle)) }

    /**
     * Zapne nebo vypne modul a zapíše to do `[modules]` vaultu. Vypnutí modulu, na kterém závisí
     * jiné zapnuté, bez [force] jen vrátí [ToggleStatus.NEEDS_CONFIRMATION] a nic nemění.
     */
    suspend fun setModule(id: String, enabled: Boolean, force: Boolean = false): ModuleToggleResult =
        io { decode(SamarCore.setModule(handle, id, enabled, force)) }

    // --- Čtení, export, přílohy, zmínky -------------------------------------------------------

    /** Poznámka [path] s textem [text] jako HTML pro režim čtení; [colorArgb] = barva textu. */
    suspend fun readingHtml(
        path: String,
        text: String,
        theme: DiagramTheme,
        colorArgb: Int,
        today: LocalDate = LocalDate.now(),
    ): ReadingHtml =
        io {
            val themeJson = CoreJson.encodeToString(DiagramTheme.serializer(), theme)
            decode(SamarCore.readingHtml(handle, path, text, themeJson, colorArgb, CoreDates.date(today)))
        }

    /** Samostatný dokument HTML (světlý, pro sdílení a export). */
    suspend fun exportHtml(path: String, text: String, today: LocalDate = LocalDate.now()): String =
        io { decode(SamarCore.exportHtml(handle, path, text, CoreDates.date(today))) }

    /** PDF poznámky. Dlouhé (sazba). */
    suspend fun exportPdf(path: String, text: String, today: LocalDate = LocalDate.now()): ByteArray =
        io { SamarCore.exportPdf(handle, path, text, CoreDates.date(today)) }

    /** Zkopíruje [source] do složky příloh poznámky [notePath] jako [fileName]; vrátí cestu a embed. */
    suspend fun importAttachment(notePath: String, source: File, fileName: String): StoredAttachment =
        io { decode(SamarCore.importAttachment(handle, notePath, source.absolutePath, fileName)) }

    /** Nepropojené zmínky poznámky [path] (název nebo alias bez odkazu). */
    suspend fun unlinkedMentions(path: String, limit: Int = 100): List<Mention> =
        io { decode(SamarCore.unlinkedMentions(handle, path, limit)) }

    // --- Plocha Domů -----------------------------------------------------------------------

    /** Plocha [name] (výchozí Domů) se stavem souboru. */
    suspend fun dashboard(name: String = DashboardOp.HOME): Dashboard = io { decode(SamarCore.dashboardRead(handle, name)) }

    /** Úprava plochy; bez [save] jen náhled (nic se nezapíše). */
    suspend fun editDashboard(op: DashboardOp, save: Boolean = true, name: String = DashboardOp.HOME): Dashboard =
        io { decode(SamarCore.dashboardEdit(handle, name, op.toJson(), save)) }

    suspend fun recentNotes(limit: Int = 40): List<RecentNote> = io { decode(SamarCore.recentNotes(handle, limit)) }

    suspend fun noteExcerpt(note: String, heading: String? = null): NoteExcerpt? =
        io { decode<NoteExcerpt?>(SamarCore.noteExcerpt(handle, note, heading)) }

    /** Okolí poznámky [center] (`""` = naposledy upravená) do hloubky [depth] pro widget Graf. */
    suspend fun localGraph(center: String, depth: Int): LocalGraph = io { decode(SamarCore.localGraph(handle, center, depth)) }

    suspend fun noteBlock(note: String, index: Int): CodeBlock? =
        io { decode<CodeBlock?>(SamarCore.noteBlock(handle, note, index)) }

    /** Připíše rychlý zápis na konec poznámky [path]; vrátí její cestu. */
    suspend fun appendToNote(path: String, text: String): String = io { decode(SamarCore.appendToNote(handle, path, text)) }

    suspend fun startupPage(): StartupPage = io { decode(SamarCore.startupPage(handle)) }

    // --- Životní cyklus --------------------------------------------------------------------

    /** Zavře vault v jádru. Opakované zavření nevadí. */
    override fun close() {
        if (closed.compareAndSet(false, true)) {
            try {
                SamarCore.closeVault(handle)
            } catch (ignored: SamarException) {
                // Zavření neznámého handle jádro nehlásí; jiná chyba zavření nemá co zachránit.
            }
        }
    }

    companion object {
        /**
         * Otevře vault ve složce [root]. Index (cache) leží v [cacheDir], globální nastavení
         * aplikace v [globalConfig] (soukromé úložiště). Index se jen otevře: naplní ho [syncIndex].
         */
        suspend fun open(root: String, cacheDir: File, globalConfig: File): VaultRepository =
            coreCall(Dispatchers.IO) {
                cacheDir.mkdirs()
                globalConfig.parentFile?.mkdirs()
                val handle = SamarCore.openVault(root, cacheDir.absolutePath, globalConfig.absolutePath)
                VaultRepository(handle, root)
            }
    }
}
