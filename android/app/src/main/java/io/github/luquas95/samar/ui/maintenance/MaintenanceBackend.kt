package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.CoreTools
import io.github.luquas95.samar.core.DeletedItems
import io.github.luquas95.samar.core.DiffLine
import io.github.luquas95.samar.core.NoteVersion
import io.github.luquas95.samar.core.VaultRepository
import java.io.File
import java.io.IOException
import java.time.Instant
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Co obrazovky Koš a Historie verzí potřebují od otevřeného vaultu (rozhraní kvůli testům bez
 * JNI). Skutečná implementace je [VaultMaintenanceBackend].
 */
interface MaintenanceBackend {
    val root: String

    suspend fun deletedItems(): DeletedItems

    suspend fun restoreTrashed(path: String): String

    suspend fun purgeTrashed(path: String?)

    suspend fun restoreOrphan(path: String): String

    suspend fun forgetHistory(path: String)

    suspend fun noteVersions(path: String): List<NoteVersion>

    suspend fun readVersion(path: String, time: String): String

    /**
     * Aktuální text poznámky přímo ze souboru (ne přes `readNote`, který by přepsal sezení
     * otevřeného editoru); `null` = soubor neexistuje nebo nejde přečíst.
     */
    suspend fun readCurrent(path: String): String?

    suspend fun diffLines(old: String, new: String): List<DiffLine>
}

/** [MaintenanceBackend] nad otevřeným vaultem. */
class VaultMaintenanceBackend(private val vault: VaultRepository) : MaintenanceBackend {
    override val root: String get() = vault.root

    override suspend fun deletedItems(): DeletedItems = vault.deletedItems()

    override suspend fun restoreTrashed(path: String): String = vault.restoreTrashed(path)

    override suspend fun purgeTrashed(path: String?) {
        vault.purgeTrashed(path)
    }

    override suspend fun restoreOrphan(path: String): String = vault.restoreOrphan(path)

    override suspend fun forgetHistory(path: String) {
        vault.forgetHistory(path)
    }

    override suspend fun noteVersions(path: String): List<NoteVersion> = vault.noteVersions(path)

    override suspend fun readVersion(path: String, time: String): String = vault.readVersion(path, time)

    override suspend fun readCurrent(path: String): String? =
        withContext(Dispatchers.IO) {
            try {
                File(vault.root, path).takeIf { it.isFile }?.readText()
            } catch (error: IOException) {
                null
            } catch (error: SecurityException) {
                null
            }
        }

    override suspend fun diffLines(old: String, new: String): List<DiffLine> = CoreTools.diffLines(old, new)
}

/** Převody časů a velikostí pro zobrazení (čisté funkce, testovatelné). */
object MaintenanceFormat {
    private val DISPLAY: DateTimeFormatter = DateTimeFormatter.ofPattern("d. M. yyyy H:mm")

    /** Verze vznikají i sekundu po sobě (stav před první úpravou), proto se sekundami. */
    private val VERSION: DateTimeFormatter = DateTimeFormatter.ofPattern("d. M. yyyy H:mm:ss")

    /** Čas smazání v UTC (`2026-12-17T08:30:00Z`) → místní čas k zobrazení; neplatný = `null`. */
    fun utcToLocal(value: String?, zone: ZoneId = ZoneId.systemDefault()): String? {
        if (value.isNullOrBlank()) return null
        return try {
            Instant.parse(value).atZone(zone).format(DISPLAY)
        } catch (error: DateTimeParseException) {
            null
        }
    }

    /** Místní čas verze (`2026-12-17T08:30:00`) → text se sekundami; neplatný = původní text. */
    fun localTime(value: String): String =
        try {
            LocalDateTime.parse(value).format(VERSION)
        } catch (error: DateTimeParseException) {
            value
        }

    /** Velikost v bajtech jako „812 B“, „3,4 kB“, „1,2 MB“. */
    fun size(bytes: Long): String =
        when {
            bytes < 1024 -> "$bytes B"
            bytes < 1024 * 1024 -> String.format(java.util.Locale.forLanguageTag("cs"), "%.1f kB", bytes / 1024.0)
            else -> String.format(java.util.Locale.forLanguageTag("cs"), "%.1f MB", bytes / (1024.0 * 1024.0))
        }

    /** Jméno k zobrazení: poslední část cesty bez `.md`. */
    fun title(path: String): String = path.substringAfterLast('/').removeSuffix(".md")

    /** Složka položky (bez jména), `""` = kořen. */
    fun folder(path: String): String = path.substringBeforeLast('/', "")
}
