package io.github.luquas95.samar.core

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

// Datové tvary hranice s jádrem v Rustu. Zrcadlí `crates/samar-ffi/src/dto.rs` a interní dokument FFI.
// Pozice v textu jsou v UTF-16 (indexy String), řádky od 0. Výčty mají výchozí hodnotu UNKNOWN,
// aby novější jádro s novou hodnotou aplikaci neshodilo (CoreJson.coerceInputValues).

// --- Vault a index ------------------------------------------------------------------------------

@Serializable
data class VersionInfo(val contract: Int, val core: String)

@Serializable
data class VaultInfo(
    val name: String,
    val root: String,
    val warnings: List<String> = emptyList(),
    val taskStatuses: List<TaskStatus> = emptyList(),
)

@Serializable
enum class StatusKind {
    @SerialName("todo") TODO,
    @SerialName("in-progress") IN_PROGRESS,
    @SerialName("done") DONE,
    @SerialName("cancelled") CANCELLED,
    @SerialName("non-task") NON_TASK,
    UNKNOWN,
}

/** Stav úkolu; [symbol] a [next] jsou vždy jeden znak. */
@Serializable
data class TaskStatus(
    val symbol: String,
    val name: String,
    val kind: StatusKind = StatusKind.UNKNOWN,
    val next: String,
)

@Serializable
data class IndexReport(val added: Int, val updated: Int, val removed: Int, val unchanged: Int)

/** Řazení stromu; [wire] je hodnota pro jádro. */
enum class TreeSort(val wire: String) {
    NAME_ASC("name-asc"),
    NAME_DESC("name-desc"),
    MODIFIED("modified"),
}

@Serializable
enum class EntryKind {
    @SerialName("folder") FOLDER,
    @SerialName("note") NOTE,
    @SerialName("document") DOCUMENT,
    @SerialName("attachment") ATTACHMENT,
    UNKNOWN,
}

/** Řádek stromu v pořadí zobrazení. Obsah složky je jen u rozbalených. */
@Serializable
data class TreeEntry(
    val path: String,
    val name: String,
    val depth: Int,
    val kind: EntryKind = EntryKind.UNKNOWN,
    /** U složky počet poznámek v ní včetně podsložek, jinak `null`. */
    val count: Int? = null,
)

/**
 * Barvy tématu aplikace pro diagramy Mermaid (`renderMermaid`, `readingHtml`); ARGB
 * (`Color.toArgb()`). [dark] vybírá tmavou nebo světlou sadu barev řad.
 */
@Serializable
data class DiagramTheme(
    val dark: Boolean,
    val background: Int,
    val text: Int,
    val muted: Int,
    val accent: Int,
)

// --- Poznámky -----------------------------------------------------------------------------------

/** Text poznámky (konce řádků `\n`, bez BOM; podobu souboru si drží jádro). */
@Serializable
data class NoteContent(val path: String, val text: String, val bom: Boolean, val crlf: Boolean)

@Serializable
enum class ExternalState {
    @SerialName("unchanged") UNCHANGED,
    @SerialName("modified") MODIFIED,
    @SerialName("deleted") DELETED,
    UNKNOWN,
}

/** Výsledek uložení: [saved] = false při konfliktu ([conflict] = MODIFIED/DELETED). */
@Serializable
data class SaveResult(val saved: Boolean, val conflict: ExternalState? = null)

/**
 * Volby editoru ze sloučeného nastavení (`editorOptions`), už ořezané do mezí:
 * [indent] 0–8 (0 = tabulátor), [autosaveDelayMs] 200–60000.
 */
@Serializable
data class EditorOptions(val indent: Int = 0, val wrap: Boolean = true, val autosaveDelayMs: Long = 1000)

/** Nová poznámka a šablona, která k ní patří podle pravidel vaultu (Kotlin ji může vyplnit). */
@Serializable
data class CreatedNote(val path: String, val template: String? = null)

@Serializable
data class RenamePlan(
    val from: String,
    val to: String,
    val changedNotes: List<String> = emptyList(),
    val ambiguous: List<String> = emptyList(),
)

/** Po přejmenování: poznámky s přepsanými odkazy (otevřené je potřeba načíst znovu). */
@Serializable
data class RenameResult(val updated: List<String> = emptyList())

// --- Hledání ------------------------------------------------------------------------------------

/** Výsledek rychlého přepínání; [positions] = nalezené znaky v [path]. */
@Serializable
data class SwitchHit(val path: String, val title: String, val score: Int, val positions: List<Int> = emptyList())

/** Výsledek fulltextu; nalezená slova jsou ve [snippet] v `[hranatých závorkách]`. */
@Serializable
data class SearchHit(val path: String, val title: String, val snippet: String)

// --- Editor -------------------------------------------------------------------------------------

/**
 * Úsek se stylem. [style]: `text` (jen tučně/kurzívou), `marker`, `heading`, `quote`, `code`,
 * `link`, `tag`, `highlight`, `comment`, `strike`, `frontmatter`, `footnote`, `task-meta`,
 * `token-keyword`, `token-function`, `token-type`, `token-constant`, `token-number`,
 * `token-string`, `token-comment`, `token-operator`, `token-property`, `token-variable`.
 * Neznámý styl kreslit jako obyčejný text.
 */
@Serializable
data class StyledSpan(val start: Int, val end: Int, val style: String, val bold: Boolean, val italic: Boolean)

/** Podbarvení nebo barva textu; [color] = `#RRGGBBAA`, `null` = výchozí zvýraznění tématu. */
@Serializable
data class ColorSpan(val start: Int, val end: Int, val color: String? = null)

@Serializable
data class TagSpan(val start: Int, val end: Int, val name: String)

@Serializable
data class MathSpan(val start: Int, val end: Int, val latex: String)

/** Zaškrtávátko `[x]` (rozsah v celém textu). */
@Serializable
data class TaskBox(val start: Int, val end: Int, val status: String, val checked: Boolean)

/**
 * Údaje o řádku. [block]: `rule`, `fence-open`, `code`, `fence-close`, `frontmatter-start`,
 * `frontmatter`, `frontmatter-end`, `callout-header`, `callout-body`.
 */
@Serializable
data class LineInfo(
    val line: Int,
    val heading: Int? = null,
    val task: TaskBox? = null,
    val block: String? = null,
    val callout: String? = null,
    val codeLanguage: String? = null,
)

/** Blok k vykreslení jako obrázek; [kind] = `mermaid` | `math`, řádky včetně ohrad. */
@Serializable
data class RenderBlock(val kind: String, val startLine: Int, val endLine: Int, val source: String)

@Serializable
data class HighlightResult(
    val spans: List<StyledSpan> = emptyList(),
    val fills: List<ColorSpan> = emptyList(),
    val tints: List<ColorSpan> = emptyList(),
    val tags: List<TagSpan> = emptyList(),
    val math: List<MathSpan> = emptyList(),
    val lines: List<LineInfo> = emptyList(),
    val blocks: List<RenderBlock> = emptyList(),
)

@Serializable
enum class CompletionKind {
    @SerialName("note") NOTE,
    @SerialName("heading") HEADING,
    @SerialName("block") BLOCK,
    @SerialName("tag") TAG,
    UNKNOWN,
}

/** Co se u kurzoru doplňuje; vybraný návrh nahradí [replaceStart]..[replaceEnd]. */
@Serializable
data class Completion(
    val kind: CompletionKind = CompletionKind.UNKNOWN,
    val note: String = "",
    val query: String,
    val replaceStart: Int,
    val replaceEnd: Int,
)

/** Návrh pro `[[`: vložit [link] (s aliasem `[[link|alias]]`, je-li [alias]). */
@Serializable
data class LinkSuggestion(val path: String, val title: String, val link: String, val alias: String? = null)

@Serializable
data class TagCount(val name: String, val files: Int)

/** Odkaz pod kurzorem; [resolved] = cesta cíle ve vaultu, `null` = neexistuje nebo [external]. */
@Serializable
data class LinkTarget(
    val kind: String,
    val target: String,
    val heading: String? = null,
    val block: String? = null,
    val alias: String? = null,
    val start: Int,
    val end: Int,
    val resolved: String? = null,
    val external: Boolean = false,
)

/** Úprava textu: nahradit [start]..[end] (před úpravou) textem [text], pak vybrat výběr (po úpravě). */
@Serializable
data class TextEdit(
    val start: Int,
    val end: Int,
    val text: String,
    val selectionStart: Int,
    val selectionEnd: Int,
)

// --- Odkazy a vlastnosti ------------------------------------------------------------------------

@Serializable
data class Backlink(
    val path: String,
    val kind: String,
    val line: Int,
    val snippet: String,
    val heading: String? = null,
    val block: String? = null,
)

@Serializable
data class OutgoingLink(
    val kind: String,
    val target: String,
    val heading: String? = null,
    val block: String? = null,
    val alias: String? = null,
    val resolved: String? = null,
    val attachment: Boolean = false,
)

@Serializable
enum class PropertyKind(val wire: String) {
    @SerialName("text") TEXT("text"),
    @SerialName("number") NUMBER("number"),
    @SerialName("date") DATE("date"),
    @SerialName("list") LIST("list"),
    @SerialName("checkbox") CHECKBOX("checkbox"),
    UNKNOWN("text"),
}

/** Vlastnost frontmatteru; [text] je vždy vyplněný, [list] u seznamu, [checked] u zaškrtávátka. */
@Serializable
data class Property(
    val key: String,
    val kind: PropertyKind = PropertyKind.UNKNOWN,
    val text: String = "",
    val list: List<String> = emptyList(),
    val checked: Boolean? = null,
)

/** [valid] = false: frontmatter má chybu YAML a vlastnosti nejde upravovat. */
@Serializable
data class PropertiesResult(val valid: Boolean, val entries: List<Property> = emptyList())

// --- Úkoly --------------------------------------------------------------------------------------

/** Úkol z indexu; [display] = text pro výsledek dotazu, [text] pro `toggleTaskInFile`. */
@Serializable
data class Task(
    val path: String,
    val line: Int,
    val depth: Int = 0,
    val parent: Int? = null,
    val status: String,
    val statusKind: StatusKind = StatusKind.UNKNOWN,
    val title: String,
    val text: String,
    val display: String = title,
    val due: String? = null,
    val scheduled: String? = null,
    val start: String? = null,
    val created: String? = null,
    val done: String? = null,
    val cancelled: String? = null,
    /** 0 = nejnižší … 4 = nejvyšší, `null` = normální. */
    val priority: Int? = null,
    val recurrence: String? = null,
    /** Opakování česky („každý den“, „každé 2 týdny v pondělí“); `null` = bez opakování. */
    val recurrenceText: String? = null,
    val id: String? = null,
    val dependsOn: List<String> = emptyList(),
    val heading: String? = null,
)

@Serializable
data class TaskGroup(val names: List<String> = emptyList(), val tasks: List<Task> = emptyList())

@Serializable
data class TaskQueryResult(
    val groups: List<TaskGroup> = emptyList(),
    val total: Int = 0,
    val errors: List<String> = emptyList(),
    val explain: List<String> = emptyList(),
    val hideBacklink: Boolean = false,
    val hideCount: Boolean = false,
    val short: Boolean = false,
)

// --- Denní poznámky a šablony -------------------------------------------------------------------

/** Období periodické poznámky; [wire] je hodnota pro jádro. */
enum class Period(val wire: String) {
    DAY("day"),
    WEEK("week"),
    MONTH("month"),
}

@Serializable
data class PeriodicNote(val path: String, val exists: Boolean, val template: String? = null)

/** Kalendář měsíce: dny s denní poznámkou, pondělí týdnů s týdenní, zda je měsíční. */
@Serializable
data class CalendarMonth(
    val days: List<String> = emptyList(),
    val weeks: List<String> = emptyList(),
    val month: Boolean = false,
)

@Serializable
enum class QuestionType {
    @SerialName("prompt") PROMPT,
    @SerialName("select") SELECT,
    UNKNOWN,
}

/** Otázka šablony; odpověď se posílá pod klíčem [key]. */
@Serializable
data class TemplateQuestion(
    val type: QuestionType = QuestionType.UNKNOWN,
    val key: String,
    val label: String,
    val options: List<String> = emptyList(),
)

/** Vyplněná šablona; [cursor] = kam postavit kurzor (UTF-16 v [text]). */
@Serializable
data class RenderedTemplate(val text: String, val cursor: Int? = null, val errors: List<String> = emptyList())

// --- Nastavení ----------------------------------------------------------------------------------

/**
 * Schéma voleb Nastavení (`settingsSchema`, kontrakt 3): stejné oddíly, názvy a popisy jako
 * okno Nastavení na počítači (`crates/samar-settings`). Které z nich Android ukazuje, určuje
 * `ui/settings/AndroidSettings`.
 */
@Serializable
data class SettingsSchema(
    val sections: List<SchemaSection> = emptyList(),
    val previewSections: List<String> = emptyList(),
    val previewNote: String = "",
    val settings: List<SchemaSetting> = emptyList(),
)

/** Oddíl skupiny Samar (`general`, `appearance`…). */
@Serializable
data class SchemaSection(val id: String, val name: String)

/** Možnost výběru. */
@Serializable
data class SchemaChoice(val value: String, val label: String)

/**
 * Volba schématu: [kind] = `bool` | `int` | `text` | `choice`, [value] platná hodnota z vrstvy
 * [source] (`default` | `global` | `vault`), [globalOnly] = zapisuje se vždy do globální vrstvy.
 * Číslo se ukazuje v jednotce [unit]: jedna zobrazená je [unitScale] uložených (mocnina deseti);
 * [step] = krok v uložených jednotkách, bez něj podle rozsahu.
 */
@Serializable
data class SchemaSetting(
    val key: String,
    val section: String,
    val label: String,
    val description: String = "",
    val kind: String,
    val min: Long? = null,
    val max: Long? = null,
    val choices: List<SchemaChoice> = emptyList(),
    val default: JsonPrimitive,
    val value: JsonPrimitive,
    val source: String = "default",
    val globalOnly: Boolean = false,
    val unit: String? = null,
    val unitScale: Long = 1,
    val step: Long? = null,
)

/** Vrstva nastavení; [wire] je hodnota pro jádro. MERGED jen ke čtení. */
enum class ConfigScope(val wire: String) {
    VAULT("vault"),
    GLOBAL("global"),
    MERGED("merged"),
}

// --- Synchronizace ------------------------------------------------------------------------------

/** Požadavek na synchronizaci (heslo a heslo šifrování drží Kotlin v Keystore, ne v config.toml). */
@Serializable
data class SyncRequest(
    val url: String,
    val user: String,
    val password: String,
    val allowHttp: Boolean = false,
    val passphrase: String? = null,
    val skip: List<String> = emptyList(),
    val confirmedDeletes: List<String> = emptyList(),
    val firstApproved: Boolean = false,
    val dryRun: Boolean = false,
    /** Přenášet i nastavení vaultu (vybrané soubory a složky v `.samar`). */
    val settings: Boolean = true,
    /** Čas do názvů kopií při konfliktu, `YYYY-MM-DD HH-MM` (viz [CoreDates.syncStamp]). */
    val now: String,
)

@Serializable
enum class SyncAction {
    @SerialName("upload") UPLOAD,
    @SerialName("download") DOWNLOAD,
    @SerialName("delete-local") DELETE_LOCAL,
    @SerialName("delete-remote") DELETE_REMOTE,
    @SerialName("merge") MERGE,
    @SerialName("compare") COMPARE,
    @SerialName("forget") FORGET,
    UNKNOWN,
}

@Serializable
data class SyncPlanItem(val action: SyncAction = SyncAction.UNKNOWN, val path: String)

/** Výsledek synchronizace. [dryRun] = jen plán (první běh bez potvrzení). */
@Serializable
data class SyncReport(
    val dryRun: Boolean = false,
    val firstRun: Boolean = false,
    val uploaded: Int = 0,
    val downloaded: Int = 0,
    val merged: Int = 0,
    val deletedLocal: Int = 0,
    val deletedRemote: Int = 0,
    val conflicts: List<String> = emptyList(),
    val errors: List<String> = emptyList(),
    val plan: List<SyncPlanItem> = emptyList(),
    val heldDeletes: List<String> = emptyList(),
    val trashRemoved: Int = 0,
)

// --- Úkoly v kalendáři (CalDAV) -----------------------------------------------------------------

/** Požadavek na synchronizaci úkolů s kalendářem (heslo drží Kotlin v Keystore). */
@Serializable
data class CalDavRequest(
    val url: String,
    val user: String,
    val password: String,
    val allowHttp: Boolean = false,
    /** Mazání potvrzená uživatelem: `href` z [CalDavReport.heldDeletes] minulého běhu. */
    val confirmedDeletes: List<String> = emptyList(),
    /** Uživatel potvrdil plán první synchronizace (jinak první běh jen ukáže plán). */
    val firstApproved: Boolean = false,
    val dryRun: Boolean = false,
    /** Místní čas `YYYY-MM-DDTHH:MM:SS` (viz [CoreDates.dateTime]). */
    val now: String,
)

/** Přihlášení pro hledání kalendářů a ověření připojení. */
@Serializable
data class CalDavLogin(val url: String, val user: String, val password: String, val allowHttp: Boolean = false)

/** Kalendář pro úkoly nalezený na serveru. */
@Serializable
data class CalDavCollection(val url: String, val name: String = "")

/** Výsledek ověření; [kind] = `ok`, `bad-login`, `not-tasks`, `missing`, `unreachable`, `unexpected`. */
@Serializable
data class CalDavCheck(val ok: Boolean = false, val kind: String = "", val message: String = "")

/** Mazání, které čeká na potvrzení; [local] = úkol se v poznámce jen označí jako zrušený. */
@Serializable
data class CalDavHeld(val href: String, val summary: String = "", val local: Boolean = false)

/** Údaj změněný na obou stranách; [noteWon] = zůstala hodnota z poznámky. */
@Serializable
data class CalDavConflict(
    val summary: String = "",
    val field: String = "",
    val kept: String = "",
    val dropped: String = "",
    val noteWon: Boolean = false,
)

/** Výsledek synchronizace úkolů. [dryRun] = jen plán (první běh bez potvrzení). */
@Serializable
data class CalDavReport(
    val dryRun: Boolean = false,
    val firstRun: Boolean = false,
    val uploaded: Int = 0,
    val changedRemote: Int = 0,
    val deletedRemote: Int = 0,
    val addedLocal: Int = 0,
    val changedLocal: Int = 0,
    val cancelledLocal: Int = 0,
    val conflicts: List<CalDavConflict> = emptyList(),
    val heldDeletes: List<CalDavHeld> = emptyList(),
    val errors: List<String> = emptyList(),
)

/** Co o minulých bězích říká stavový soubor vaultu; [cancels] = čekající změny jen ruší úkoly v poznámkách. */
@Serializable
data class CalDavEarlier(val atMillis: Long = 0, val held: Int = 0, val cancels: Boolean = false)

// --- Koš a historie verzí -----------------------------------------------------------------------

/** Položka koše vaultu; [deleted] = čas smazání v UTC (`YYYY-MM-DDTHH:MM:SSZ`), `null` = neznámý. */
@Serializable
data class TrashItem(val path: String, val deleted: String? = null, val isDir: Boolean = false)

/** Historie smazané poznámky: [versions] = počet verzí, [latest] = čas poslední (místní). */
@Serializable
data class OrphanHistory(val path: String, val versions: Int, val latest: String)

@Serializable
data class DeletedItems(val trash: List<TrashItem> = emptyList(), val orphans: List<OrphanHistory> = emptyList())

/** Verze poznámky v historii; [time] = místní čas `YYYY-MM-DDTHH:MM:SS` (klíč pro `readVersion`). */
@Serializable
data class NoteVersion(val time: String, val bytes: Long = 0)

@Serializable
enum class DiffKind {
    @SerialName("same") SAME,
    @SerialName("added") ADDED,
    @SerialName("removed") REMOVED,
    UNKNOWN,
}

@Serializable
data class DiffLine(val kind: DiffKind = DiffKind.UNKNOWN, val text: String)

// --- Moduly -------------------------------------------------------------------------------------

/** Vestavěný modul (ADR 0009) se stavem podle `[modules]` v nastavení vaultu. */
@Serializable
data class ModuleInfo(
    val id: String,
    val name: String,
    val description: String = "",
    val depends: List<String> = emptyList(),
    val enabled: Boolean,
    val defaultEnabled: Boolean = true,
)

@Serializable
enum class ToggleStatus {
    @SerialName("done") DONE,
    @SerialName("needs-confirmation") NEEDS_CONFIRMATION,
    @SerialName("unknown") UNKNOWN_MODULE,
    UNKNOWN,
}

/** Výsledek zapnutí nebo vypnutí modulu: [changed] = moduly se změněným stavem, [dependents] = co by vypnutí vypnulo navíc. */
@Serializable
data class ModuleToggleResult(
    val status: ToggleStatus = ToggleStatus.UNKNOWN,
    val changed: List<String> = emptyList(),
    val dependents: List<String> = emptyList(),
    val warnings: List<String> = emptyList(),
)

// --- Čtení, osnova, přílohy ---------------------------------------------------------------------

/** Poznámka vykreslená pro režim čtení (fragment HTML bez stylu; styl přidá aplikace). */
@Serializable
data class ReadingHtml(val html: String)

/** Nadpis poznámky (osnova); [line] od 0, [text] bez značek Markdownu. */
@Serializable
data class NoteHeading(val line: Int, val level: Int, val text: String)

/** Uložená příloha: [path] ve vaultu a [embed] k vložení do poznámky (`![[obr.png]]`). */
@Serializable
data class StoredAttachment(val path: String, val embed: String)

/** Nepropojená zmínka poznámky v jiné poznámce [path] na řádku [line]. */
@Serializable
data class Mention(val path: String, val line: Int, val snippet: String)

// --- Plocha Domů (kontrakt 4, ADR 0058) ---------------------------------------------------------

/**
 * Plocha z jádra (`dashboardRead`, `dashboardEdit`). Rozložení a pravidla mřížky jsou v jádru
 * (`samar_core::dashboard`), aplikace jen kreslí; úpravy posílá jako [DashboardOp].
 */
@Serializable
data class Dashboard(
    val name: String,
    val title: String = "",
    /** `missing` (výchozí plocha bez souboru), `loaded`, `corrupt` (důvod v [error]). */
    val file: String = "missing",
    val error: String? = null,
    /** Odložená kopie poškozeného souboru, kterou vytvořila tato úprava. */
    val backup: String? = null,
    /** Pořadí widgetu přidaného touto úpravou. */
    val added: Int? = null,
    val columns: Int = 12,
    val maxRows: Int = 24,
    val maxWidgets: Int = 200,
    val full: Boolean = false,
    val rows: Int = 0,
    /** Pořadí čtení (po řádcích, pak sloupcích): dlaždice pod sebou na telefonu. */
    val order: List<Int> = emptyList(),
    val widgets: List<DashboardWidget> = emptyList(),
    val kinds: List<WidgetKindInfo> = emptyList(),
    val todayQuery: String = "",
) {
    val corrupt: Boolean get() = file == "corrupt"
}

/** Widget plochy; [index] = pořadí v souboru (argument úprav), [kind] = druh ze souboru. */
@Serializable
data class DashboardWidget(
    val index: Int,
    val kind: String,
    val known: Boolean = true,
    val title: String = "",
    val module: String? = null,
    /** Modul widgetu je zapnutý. */
    val enabled: Boolean = true,
    val x: Int = 0,
    val y: Int = 0,
    val w: Int = 1,
    val h: Int = 1,
    val minW: Int = 1,
    val minH: Int = 1,
    val options: JsonObject = JsonObject(emptyMap()),
    /** Cesta poznámky z volby `note` (s `.md`). */
    val notePath: String? = null,
    /** Dotaz `tasks` widgetu Úkoly. */
    val taskQuery: String? = null,
    /**
     * Pořadí widgetu před úpravou (`dashboardEdit`); `null` = nový nebo po „Vrátit výchozí“.
     * Uložená plocha se řadí podle polohy, takže se pořadí po úpravě mění.
     */
    val before: Int? = null,
) {
    /** Textová volba (prázdná, když chybí). */
    fun text(key: String): String = (options[key] as? JsonPrimitive)?.takeIf { it.isString }?.content.orEmpty()

    /** Číselná volba. */
    fun int(key: String): Long? = (options[key] as? JsonPrimitive)?.takeIf { !it.isString }?.content?.toLongOrNull()
}

/** Druh widgetu pro nabídku „Přidat widget“. */
@Serializable
data class WidgetKindInfo(
    val id: String,
    val name: String,
    val description: String = "",
    val module: String? = null,
    val enabled: Boolean = true,
    val w: Int = 4,
    val h: Int = 3,
    val minW: Int = 1,
    val minH: Int = 1,
)

/** Nedávná poznámka (`recentNotes`). */
@Serializable
data class RecentNote(val path: String, val title: String, val folder: String = "", val mtimeMs: Long = 0)

/** Úryvek poznámky (`noteExcerpt`): řádky náhledu bez značek Markdownu. */
@Serializable
data class NoteExcerpt(
    val path: String,
    val title: String,
    val fragmentMissing: Boolean = false,
    val empty: Boolean = false,
    val lines: List<ExcerptLine> = emptyList(),
)

@Serializable
data class ExcerptLine(val text: String, val bold: Boolean = false)

/**
 * Okolí poznámky pro widget Graf (`localGraph`, kontrakt 5). [center] `null` = není co ukázat
 * (nic vybráno a vault bez poznámek), [found] `false` = poznámka neexistuje. Střed je v [nodes]
 * první; [edges] jsou dvojice indexů do [nodes].
 */
@Serializable
data class LocalGraph(
    val center: String? = null,
    val title: String = "",
    val found: Boolean = false,
    val depth: Int = 1,
    val nodes: List<GraphNode> = emptyList(),
    val edges: List<List<Int>> = emptyList(),
    val truncated: Boolean = false,
    val total: Int = 0,
)

/** Uzel grafu: poloha [x], [y] v rozsahu −1..1 (rozmístění spočítalo jádro). */
@Serializable
data class GraphNode(
    val path: String,
    val title: String,
    val center: Boolean = false,
    val x: Float = 0f,
    val y: Float = 0f,
    val degree: Int = 0,
    val distance: Int = 0,
)

/** Blok kódu z poznámky (`noteBlock`). */
@Serializable
data class CodeBlock(val path: String, val language: String = "", val source: String = "")

/** Co otevřít po otevření vaultu (`startupPage`, „Při spuštění otevřít“). */
@Serializable
data class StartupPage(val choice: String = "home", val explicit: Boolean = false, val homepage: String? = null)
