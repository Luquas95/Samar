package io.github.luquas95.samar.ui.search

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import io.github.luquas95.samar.core.Backlink
import io.github.luquas95.samar.core.ErrorCode
import io.github.luquas95.samar.core.Mention
import io.github.luquas95.samar.core.OutgoingLink
import io.github.luquas95.samar.core.SamarException
import io.github.luquas95.samar.ui.common.createNoteWithTemplate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Zpětné odkazy z jedné poznámky, seřazené podle řádku. */
data class BacklinkGroup(val path: String, val links: List<Backlink>)

/** Nepropojené zmínky z jedné poznámky, seřazené podle řádku. */
data class MentionGroup(val path: String, val mentions: List<Mention>)

/** Zmínky po poznámkách (podle cesty), v každé podle řádku. */
fun groupMentions(mentions: List<Mention>): List<MentionGroup> =
    mentions
        .groupBy { it.path }
        .map { (path, items) -> MentionGroup(path, items.sortedBy { it.line }) }
        .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.path })

/** Druh odchozího odkazu pro zobrazení. */
enum class OutgoingType {
    /** Existující poznámka (jde otevřít v editoru). */
    NOTE,

    /** Existující příloha (obrázek, PDF). */
    ATTACHMENT,

    /** Cíl neexistuje; poznámku jde založit. */
    MISSING_NOTE,

    /** Cíl neexistuje a není to poznámka (chybějící příloha). */
    MISSING_ATTACHMENT,

    /** Adresa na webu (`https://…`, `mailto:`). */
    EXTERNAL,
}

data class OutgoingItem(val link: OutgoingLink, val type: OutgoingType)

/** Odchozí odkazy rozdělené do oddílů v pořadí zobrazení. */
data class OutgoingSections(
    val notes: List<OutgoingItem> = emptyList(),
    val missing: List<OutgoingItem> = emptyList(),
    val attachments: List<OutgoingItem> = emptyList(),
    val external: List<OutgoingItem> = emptyList(),
) {
    val isEmpty: Boolean get() = notes.isEmpty() && missing.isEmpty() && attachments.isEmpty() && external.isEmpty()

    val count: Int get() = notes.size + missing.size + attachments.size + external.size
}

private val URL_SCHEME = Regex("^[A-Za-z][A-Za-z0-9+.-]*:")

/** Druh odchozího odkazu podle polí kontraktu. */
fun classify(link: OutgoingLink): OutgoingType =
    when {
        link.resolved != null && link.attachment -> OutgoingType.ATTACHMENT
        link.resolved != null -> OutgoingType.NOTE
        URL_SCHEME.containsMatchIn(link.target) -> OutgoingType.EXTERNAL
        newNotePathFor(link.target) != null && !link.attachment -> OutgoingType.MISSING_NOTE
        else -> OutgoingType.MISSING_ATTACHMENT
    }

/**
 * Cesta nové poznámky pro neexistující cíl odkazu ([OutgoingLink.target] je bez nadpisu a
 * bloku): přidá `.md`, cíl s jinou příponou (příloha) dá `null`.
 */
fun newNotePathFor(target: String): String? {
    val clean = target.substringBefore('#').substringBefore('|').trim().trim('/')
    if (clean.isEmpty()) return null
    val name = clean.substringAfterLast('/')
    if (name.isEmpty() || name == "." || name == "..") return null
    if (clean.split('/').any { it == ".." }) return null
    if (clean.endsWith(".md", ignoreCase = true)) return clean
    val extension = name.substringAfterLast('.', missingDelimiterValue = "")
    // Tečka ve jménu poznámky („v1.2 plán“) příponou není: přípona je krátká a bez mezer.
    val looksLikeExtension = extension.isNotEmpty() && extension.length <= 5 && extension.all { it.isLetterOrDigit() } &&
        extension.any { it.isLetter() }
    return if (looksLikeExtension) null else "$clean.md"
}

/** Zpětné odkazy po poznámkách (podle cesty), v každé podle řádku. */
fun groupBacklinks(links: List<Backlink>): List<BacklinkGroup> =
    links
        .groupBy { it.path }
        .map { (path, items) -> BacklinkGroup(path, items.sortedBy { it.line }) }
        .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.path })

/** Odchozí odkazy do oddílů; stejný cíl se ukáže jednou. */
fun sectionsOf(links: List<OutgoingLink>): OutgoingSections {
    val unique =
        links.distinctBy { listOf(it.resolved ?: it.target, it.heading, it.block, it.kind == "embed") }
    val items = unique.map { OutgoingItem(it, classify(it)) }
    fun pick(vararg types: OutgoingType) =
        items.filter { it.type in types }.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.link.resolved ?: it.link.target })
    return OutgoingSections(
        notes = pick(OutgoingType.NOTE),
        missing = pick(OutgoingType.MISSING_NOTE, OutgoingType.MISSING_ATTACHMENT),
        attachments = pick(OutgoingType.ATTACHMENT),
        external = items.filter { it.type == OutgoingType.EXTERNAL },
    )
}

data class LinksState(
    val path: String,
    val backlinks: Load<List<BacklinkGroup>> = Load.Loading,
    val outgoing: Load<OutgoingSections> = Load.Loading,
    /** Nepropojené zmínky (název poznámky v textu bez odkazu). */
    val mentions: Load<List<MentionGroup>> = Load.Loading,
    /** Zakládá se poznámka pro neexistující odkaz. */
    val creating: Boolean = false,
    val createError: LoadError? = null,
    val open: OpenRequest? = null,
) {
    val backlinkCount: Int? get() = backlinks.valueOrNull?.sumOf { it.links.size }

    val outgoingCount: Int? get() = outgoing.valueOrNull?.count

    val mentionCount: Int? get() = mentions.valueOrNull?.sumOf { it.mentions.size }
}

/** Logika obrazovky Odkazy: zpětné a odchozí odkazy poznámky [path]. */
class LinksController(
    private val scope: CoroutineScope,
    private val source: () -> SearchSource?,
    path: String,
) {
    private val mutableState = MutableStateFlow(LinksState(path = path))
    private var loadJob: Job? = null

    val state: StateFlow<LinksState> = mutableState.asStateFlow()

    init {
        refresh()
    }

    fun refresh() {
        val path = mutableState.value.path
        loadJob?.cancel()
        mutableState.update { it.copy(backlinks = Load.Loading, outgoing = Load.Loading, mentions = Load.Loading) }
        loadJob =
            scope.launch {
                val vault = source()
                if (vault == null) {
                    val failed = Load.Failed(LoadError.NoVault)
                    mutableState.update { it.copy(backlinks = failed, outgoing = failed, mentions = failed) }
                    return@launch
                }
                coroutineScope {
                    val backlinks = async { loadOf { groupBacklinks(vault.backlinks(path)) } }
                    val outgoing = async { loadOf { sectionsOf(vault.outgoingLinks(path)) } }
                    val mentions = async { loadOf { groupMentions(vault.unlinkedMentions(path)) } }
                    val backlinksResult = backlinks.await()
                    val outgoingResult = outgoing.await()
                    val mentionsResult = mentions.await()
                    mutableState.update {
                        it.copy(backlinks = backlinksResult, outgoing = outgoingResult, mentions = mentionsResult)
                    }
                }
            }
    }

    /** Založí poznámku pro neexistující cíl a otevře ji (existuje-li už, jen ji otevře). */
    fun createMissing(target: String) {
        val notePath = newNotePathFor(target) ?: return
        if (mutableState.value.creating) return
        mutableState.update { it.copy(creating = true, createError = null) }
        scope.launch {
            val vault = source()
            if (vault == null) {
                mutableState.update { it.copy(creating = false, createError = LoadError.NoVault) }
                return@launch
            }
            try {
                // Stejně jako strom (ui/vault): šablona podle pravidel vaultu. Chyba šablony
                // poznámku nezruší, zůstane prázdná.
                val created =
                    createNoteWithTemplate(
                        path = notePath,
                        create = { vault.createNote(it) },
                        render = { template, newPath -> vault.renderTemplate(template, newPath) },
                        save = { newPath, text -> vault.saveNote(newPath, text) },
                    )
                mutableState.update { it.copy(creating = false, open = OpenRequest(created.path, cursor = created.cursor)) }
            } catch (error: SamarException) {
                if (error.code == ErrorCode.ALREADY_EXISTS) {
                    mutableState.update { it.copy(creating = false, open = OpenRequest(notePath)) }
                } else {
                    mutableState.update { it.copy(creating = false, createError = LoadError.Core(error)) }
                }
            }
        }
    }

    fun dismissCreateError() {
        mutableState.update { it.copy(createError = null) }
    }

    fun onOpened() {
        mutableState.update { it.copy(open = null) }
    }

    private suspend fun <T> loadOf(block: suspend () -> T): Load<T> =
        try {
            Load.Ready(block())
        } catch (error: SamarException) {
            Load.Failed(LoadError.Core(error))
        }
}

class LinksViewModel(source: () -> SearchSource?, path: String) : ViewModel() {
    private val controller = LinksController(viewModelScope, source, path)

    val state: StateFlow<LinksState> = controller.state

    fun refresh() = controller.refresh()

    fun createMissing(target: String) = controller.createMissing(target)

    fun dismissCreateError() = controller.dismissCreateError()

    fun onOpened() = controller.onOpened()
}
