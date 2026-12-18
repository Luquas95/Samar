package io.github.luquas95.samar.ui.vault

import io.github.luquas95.samar.core.EntryKind

/** Proč jméno souboru nebo složky nejde použít. */
enum class NameProblem { EMPTY, RESERVED, HIDDEN, FORBIDDEN_CHAR, TOO_LONG }

/**
 * Čistá logika cest balíku A (bez Androidu, testovaná v `VaultPathsTest`). Cesty ve vaultu jsou
 * relativní, oddělovač `/`, kořen = prázdný řetězec.
 */
object VaultPaths {
    private const val MD = ".md"
    private const val MAX_NAME_BYTES = 255
    private const val MAX_SUGGESTED = 60
    private val FORBIDDEN = setOf('/', '\\', ':', '*', '?', '"', '<', '>', '|')
    private val NUMBERED = Regex("^(.*) (\\d{1,6})$")

    /** Autorita poskytovatele dokumentů sdíleného úložiště Androidu. */
    const val EXTERNAL_STORAGE_AUTHORITY = "com.android.externalstorage.documents"

    fun parentOf(path: String): String = path.substringBeforeLast('/', missingDelimiterValue = "")

    fun nameOf(path: String): String = path.substringAfterLast('/')

    fun join(parent: String, name: String): String = if (parent.isEmpty()) name else "$parent/$name"

    /** [path] je [ancestor] nebo leží uvnitř něj; kořen (`""`) obsahuje vše. */
    fun isSameOrInside(path: String, ancestor: String): Boolean =
        ancestor.isEmpty() || path == ancestor || path.startsWith("$ancestor/")

    /** Všechny nadřazené složky [path] (bez kořene): `a/b/c.md` → `a`, `a/b`. */
    fun ancestors(path: String): Set<String> {
        val parts = path.split('/')
        return (1 until parts.size).mapTo(LinkedHashSet()) { parts.take(it).joinToString("/") }
    }

    fun isNoteName(name: String): Boolean = name.length > MD.length && name.endsWith(MD, ignoreCase = true)

    /** Jméno bez přípony `.md` (jen u poznámek). */
    fun stemOf(name: String): String = if (isNoteName(name)) name.dropLast(MD.length) else name

    /** Jméno řádku stromu: poznámky bez `.md`. */
    fun displayName(name: String, kind: EntryKind): String = if (kind == EntryKind.NOTE) stemOf(name) else name

    /** Jméno souboru poznámky z [input] (doplní `.md`). */
    fun noteFileName(input: String): String {
        val name = input.trim()
        return if (name.endsWith(MD, ignoreCase = true)) name else name + MD
    }

    /** Kontrola jména souboru nebo složky; `null` = v pořádku. */
    fun validateName(input: String): NameProblem? {
        val name = input.trim()
        return when {
            name.isEmpty() -> NameProblem.EMPTY
            name == "." || name == ".." -> NameProblem.RESERVED
            name.startsWith('.') -> NameProblem.HIDDEN
            name.any { it in FORBIDDEN || it < ' ' } -> NameProblem.FORBIDDEN_CHAR
            name.toByteArray(Charsets.UTF_8).size > MAX_NAME_BYTES -> NameProblem.TOO_LONG
            else -> null
        }
    }

    /** Kontrola jména poznámky zadaného bez přípony nebo s ní. */
    fun validateNoteName(input: String): NameProblem? {
        val stem = input.trim().let { if (it.endsWith(MD, ignoreCase = true)) it.dropLast(MD.length) else it }
        return validateName(stem) ?: validateName(noteFileName(input))
    }

    /**
     * Další volné jméno po kolizi: `a.md` → `a 2.md`, `a 2.md` → `a 3.md`. [hasExtension] = false
     * u složek (tečka ve jménu není přípona).
     */
    fun nextCandidate(name: String, hasExtension: Boolean = true): String {
        val dot = if (hasExtension) name.lastIndexOf('.').takeIf { it > 0 } ?: name.length else name.length
        val stem = name.substring(0, dot)
        val extension = name.substring(dot)
        val match = NUMBERED.find(stem)
        val number = match?.groupValues?.get(2)?.toIntOrNull()
        return if (match != null && number != null) {
            "${match.groupValues[1]} ${number + 1}$extension"
        } else {
            "$stem 2$extension"
        }
    }

    /** Rozbalené složky po přejmenování [from] na [to] (i vnořené). */
    fun renameExpanded(expanded: Set<String>, from: String, to: String): Set<String> =
        expanded.mapTo(LinkedHashSet()) { path ->
            if (from.isNotEmpty() && isSameOrInside(path, from)) to + path.substring(from.length) else path
        }

    /** Rozbalené složky po smazání [path] (i vnořené). */
    fun removeExpanded(expanded: Set<String>, path: String): Set<String> =
        if (path.isEmpty()) expanded else expanded.filterNotTo(LinkedHashSet()) { isSameOrInside(it, path) }

    /**
     * Kam jde položku [entryPath] přesunout: kořen (`""`) a složky [folders] kromě současné
     * nadřazené složky a (u složky) jí samé a jejích podsložek.
     */
    fun moveTargets(folders: List<String>, entryPath: String, entryIsFolder: Boolean): List<String> {
        val parent = parentOf(entryPath)
        return (listOf("") + folders).distinct().filter { target ->
            target != parent && !(entryIsFolder && isSameOrInside(target, entryPath))
        }
    }

    /** Absolutní cesta bez `.`, `..` a zdvojených lomítek; vždy začíná `/`. */
    fun normalizeAbsolute(path: String): String {
        val parts = ArrayDeque<String>()
        for (part in path.split('/')) {
            when (part) {
                "", "." -> Unit
                ".." -> parts.removeLastOrNull()
                else -> parts.addLast(part)
            }
        }
        return "/" + parts.joinToString("/")
    }

    /** Cesta souboru [absolute] relativně k vaultu [root]; `null` = mimo vault (nebo kořen sám). */
    fun relativeToVault(root: String, absolute: String): String? {
        val base = normalizeAbsolute(root)
        val target = normalizeAbsolute(absolute)
        if (base == "/") return target.removePrefix("/").ifEmpty { null }
        return if (target.startsWith("$base/")) target.substring(base.length + 1).ifEmpty { null } else null
    }

    /**
     * Skutečná cesta souboru z adresy `content://`, když ji jde poznat: dokument poskytovatele
     * sdíleného úložiště (`primary:projekty/a.md`), nebo cesta obsahující [storageRoot]
     * (poskytovatelé souborů správců souborů). Jinak `null` (soubor se zkopíruje).
     */
    fun storagePathOf(authority: String?, documentId: String?, decodedPath: String?, storageRoot: String): String? {
        val root = normalizeAbsolute(storageRoot)
        if (authority == EXTERNAL_STORAGE_AUTHORITY && documentId != null && documentId.startsWith("primary:")) {
            return normalizeAbsolute(root + "/" + documentId.removePrefix("primary:"))
        }
        val path = decodedPath ?: return null
        val index = path.indexOf("$root/")
        return if (index >= 0) normalizeAbsolute(path.substring(index)) else null
    }

    /** Text bez BOM a s konci řádků `\n`. */
    fun normalizeText(text: String): String = text.removePrefix("\uFEFF").replace("\r\n", "\n").replace('\r', '\n')

    /**
     * Návrh jména poznámky (bez `.md`) ze sdíleného textu: předmět, jinak první neprázdný řádek
     * bez značek nadpisu. Nepovolené znaky se nahradí mezerou; prázdný výsledek = `""`.
     */
    fun suggestNoteName(subject: String?, text: String): String {
        val source =
            subject?.takeIf { it.isNotBlank() }
                ?: text.lineSequence().map { it.trim().trimStart('#').trim() }.firstOrNull { it.isNotEmpty() }
                ?: return ""
        val cleaned =
            source
                .map { if (it in FORBIDDEN || it < ' ') ' ' else it }
                .joinToString("")
                .replace(Regex("\\s+"), " ")
                .trim()
                .trimStart('.')
                .trim()
        return cleaned.take(MAX_SUGGESTED).trimEnd()
    }

    /** Připojí [addition] na konec poznámky [existing] jako nový odstavec. */
    fun appendBlock(existing: String, addition: String): String {
        val head = existing.trimEnd('\n')
        val tail = addition.trim('\n')
        return if (head.isEmpty()) "$tail\n" else "$head\n\n$tail\n"
    }
}
