package io.github.luquas95.samar.ui.vault

import android.content.Context
import android.content.SharedPreferences
import android.net.Uri
import android.os.Environment
import android.provider.OpenableColumns
import io.github.luquas95.samar.core.TreeSort
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// Úložiště balíku A: historie vaultů (SharedPreferences `vaults`), procházení složek na disku
// a čtení souborů z jiných aplikací. ViewModely je znají jen přes rozhraní.

/** Naposledy otevřené vaulty a stav stromu (rozbalené složky, řazení). */
interface VaultHistory {
    /** Absolutní cesty vaultů, nejnovější první. */
    fun recent(): List<String>

    /** Přidá [root] na začátek seznamu (bez duplicit, nejvýš [MAX_RECENT]). */
    fun addRecent(root: String)

    fun removeRecent(root: String)

    /** Vault, který se otevře při startu; `null` = ukázat výběr. */
    var last: String?

    /** Naposledy procházená složka ve výběru vaultu. */
    var lastBrowse: String?

    /** Řazení stromu (společné pro všechny vaulty). */
    var sort: TreeSort

    fun expanded(root: String): Set<String>

    fun setExpanded(root: String, paths: Set<String>)

    companion object {
        const val MAX_RECENT = 10
    }
}

/**
 * Zapomene naposledy otevřený vault, aby ho výběr vaultu při příštím zobrazení hned znovu
 * neotevřel. Pro jiné balíky (Nastavení → Přepnout vault); strom to dělá sám při zavření vaultu.
 */
fun forgetLastVault(context: Context) {
    PrefsVaultHistory(context).last = null
}

/** [VaultHistory] v SharedPreferences `vaults`. */
internal class PrefsVaultHistory(context: Context) : VaultHistory {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    override fun recent(): List<String> =
        prefs.getString(KEY_RECENT, null)
            ?.split('\n')
            ?.filter { it.isNotBlank() }
            .orEmpty()

    override fun addRecent(root: String) {
        val list = (listOf(root) + recent().filter { it != root }).take(VaultHistory.MAX_RECENT)
        prefs.edit().putString(KEY_RECENT, list.joinToString("\n")).apply()
    }

    override fun removeRecent(root: String) {
        val list = recent().filter { it != root }
        prefs.edit().putString(KEY_RECENT, list.joinToString("\n")).remove(KEY_EXPANDED + root).apply()
        if (last == root) last = null
    }

    override var last: String?
        get() = prefs.getString(KEY_LAST, null)
        set(value) {
            prefs.edit().apply { if (value == null) remove(KEY_LAST) else putString(KEY_LAST, value) }.apply()
        }

    override var lastBrowse: String?
        get() = prefs.getString(KEY_BROWSE, null)
        set(value) {
            prefs.edit().apply { if (value == null) remove(KEY_BROWSE) else putString(KEY_BROWSE, value) }.apply()
        }

    override var sort: TreeSort
        get() {
            val stored = prefs.getString(KEY_SORT, null)
            return TreeSort.entries.firstOrNull { it.wire == stored } ?: TreeSort.NAME_ASC
        }
        set(value) {
            prefs.edit().putString(KEY_SORT, value.wire).apply()
        }

    override fun expanded(root: String): Set<String> = prefs.getStringSet(KEY_EXPANDED + root, null)?.toSet().orEmpty()

    override fun setExpanded(root: String, paths: Set<String>) {
        prefs.edit().putStringSet(KEY_EXPANDED + root, HashSet(paths)).apply()
    }

    private companion object {
        const val PREFS = "vaults"
        const val KEY_RECENT = "recent"
        const val KEY_LAST = "last"
        const val KEY_BROWSE = "browse"
        const val KEY_SORT = "sort"
        const val KEY_EXPANDED = "expanded:"
    }
}

/** Složka na disku ve výběru vaultu; [vaultLike] = obsahuje `.samar` nebo `.obsidian`. */
data class FolderItem(val path: String, val name: String, val vaultLike: Boolean)

enum class FolderProblem { NOT_FOUND, NOT_READABLE, EXISTS, CREATE_FAILED }

class FolderException(val problem: FolderProblem) : Exception(problem.name)

/** Procházení sdíleného úložiště přímými cestami (s oprávněním „Přístup ke všem souborům“). */
interface LocalFolders {
    /** Kořen sdíleného úložiště (`/storage/emulated/0`). */
    val storageRoot: String

    fun isDirectory(path: String): Boolean

    /** Podsložky [path] (bez skrytých), abecedně. Chyba = [FolderException]. */
    suspend fun list(path: String): List<FolderItem>

    /** Založí složku [name] v [parent]; vrátí její cestu. Chyba = [FolderException]. */
    suspend fun create(parent: String, name: String): String

    /**
     * Skutečná cesta složky [path]: bez odkazů (`/sdcard`) a se skutečnou velikostí písmen
     * (`documents` → `Documents`). Výchozí implementace cestu nemění.
     */
    suspend fun realPath(path: String): String = path
}

internal class DiskFolders(
    override val storageRoot: String = Environment.getExternalStorageDirectory().absolutePath,
) : LocalFolders {
    override fun isDirectory(path: String): Boolean = File(path).isDirectory

    override suspend fun list(path: String): List<FolderItem> =
        withContext(Dispatchers.IO) {
            val dir = File(path)
            if (!dir.isDirectory) throw FolderException(FolderProblem.NOT_FOUND)
            val children = dir.listFiles() ?: throw FolderException(FolderProblem.NOT_READABLE)
            children
                .asSequence()
                .filter { it.isDirectory && !it.name.startsWith('.') }
                .map { child ->
                    FolderItem(
                        path = child.absolutePath,
                        name = child.name,
                        vaultLike = File(child, ".samar").isDirectory || File(child, ".obsidian").isDirectory,
                    )
                }
                .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.name })
                .toList()
        }

    override suspend fun create(parent: String, name: String): String =
        withContext(Dispatchers.IO) {
            val dir = File(parent, name)
            if (dir.exists()) throw FolderException(FolderProblem.EXISTS)
            if (!dir.mkdirs()) throw FolderException(FolderProblem.CREATE_FAILED)
            dir.absolutePath
        }

    override suspend fun realPath(path: String): String =
        withContext(Dispatchers.IO) {
            val canonical =
                try {
                    File(path).canonicalPath
                } catch (error: IOException) {
                    null
                }
            // Sdílené úložiště nerozlišuje velikost písmen a canonicalPath ji neopraví.
            VaultPaths.realCasePath(path, storageRoot, canonical) { dir -> File(dir).list()?.toList() }
        }
}

/** Odkud se soubor přebírá do vaultu. */
sealed interface ImportSource {
    /** `content://` z jiné aplikace. */
    data class Content(val uri: String) : ImportSource

    /** Soubor na disku mimo vault. */
    data class LocalFile(val path: String) : ImportSource
}

/** Přečtený soubor: jméno (`null` = neznámé) a text (konce řádků `\n`, bez BOM). */
data class ImportedFile(val name: String?, val text: String)

enum class ImportProblem { UNREADABLE, NOT_TEXT, TOO_LARGE }

class ImportException(val problem: ImportProblem, cause: Throwable? = null) : Exception(problem.name, cause)

/** Čte soubory z jiných aplikací. Chyba = [ImportException]. */
interface ContentImporter {
    suspend fun read(source: ImportSource): ImportedFile
}

internal class ResolverImporter(context: Context) : ContentImporter {
    private val appContext = context.applicationContext

    override suspend fun read(source: ImportSource): ImportedFile =
        withContext(Dispatchers.IO) {
            try {
                when (source) {
                    is ImportSource.Content -> readContent(Uri.parse(source.uri))
                    is ImportSource.LocalFile -> readFile(File(source.path))
                }
            } catch (error: IOException) {
                throw ImportException(ImportProblem.UNREADABLE, error)
            } catch (error: SecurityException) {
                throw ImportException(ImportProblem.UNREADABLE, error)
            } catch (error: IllegalArgumentException) {
                throw ImportException(ImportProblem.UNREADABLE, error)
            }
        }

    private fun readContent(uri: Uri): ImportedFile {
        val resolver = appContext.contentResolver
        val name =
            resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                val column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (column >= 0 && cursor.moveToFirst()) cursor.getString(column) else null
            } ?: uri.lastPathSegment?.substringAfterLast('/')
        val bytes = resolver.openInputStream(uri)?.use { readLimited(it) } ?: throw IOException(uri.toString())
        return ImportedFile(name?.takeIf { it.isNotBlank() }, decode(bytes))
    }

    private fun readFile(file: File): ImportedFile {
        if (file.length() > MAX_BYTES) throw ImportException(ImportProblem.TOO_LARGE)
        val bytes = file.inputStream().use { readLimited(it) }
        return ImportedFile(file.name, decode(bytes))
    }

    private fun readLimited(input: InputStream): ByteArray {
        val output = ByteArrayOutputStream()
        val buffer = ByteArray(BUFFER)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            output.write(buffer, 0, read)
            if (output.size() > MAX_BYTES) throw ImportException(ImportProblem.TOO_LARGE)
        }
        return output.toByteArray()
    }

    private fun decode(bytes: ByteArray): String {
        val decoder =
            Charsets.UTF_8
                .newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
        val text =
            try {
                decoder.decode(ByteBuffer.wrap(bytes)).toString()
            } catch (error: CharacterCodingException) {
                throw ImportException(ImportProblem.NOT_TEXT, error)
            }
        return VaultPaths.normalizeText(text)
    }

    private companion object {
        const val MAX_BYTES = 10 * 1024 * 1024
        const val BUFFER = 64 * 1024
    }
}
