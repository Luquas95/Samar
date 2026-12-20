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
    private val CASE_INSENSITIVE_ROOTS = listOf("/storage", "/sdcard", "/mnt/sdcard")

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

    /**
     * Cesta souboru [absolute] relativně k vaultu [root]; `null` = mimo vault (nebo kořen sám).
     * S [ignoreCase] se kořen porovná bez ohledu na velikost písmen (sdílené úložiště Androidu
     * je nerozlišuje, `Documents` a `documents` je táž složka); relativní část zůstane, jak je
     * v [absolute].
     */
    fun relativeToVault(root: String, absolute: String, ignoreCase: Boolean = false): String? {
        val base = normalizeAbsolute(root)
        val target = normalizeAbsolute(absolute)
        if (base == "/") return target.removePrefix("/").ifEmpty { null }
        return if (target.startsWith("$base/", ignoreCase = ignoreCase)) {
            target.substring(base.length + 1).ifEmpty { null }
        } else {
            null
        }
    }

    /**
     * Cesta leží ve sdíleném úložišti Androidu (vnitřní úložiště i karty pod `/storage`, odkaz
     * `/sdcard`), kde souborový systém nerozlišuje velikost písmen.
     */
    fun isCaseInsensitiveStorage(path: String): Boolean {
        val normalized = normalizeAbsolute(path)
        return CASE_INSENSITIVE_ROOTS.any { normalized == it || normalized.startsWith("$it/") }
    }

    /**
     * [path] se skutečnou velikostí písmen složek a souborů pod [base]: každá část cesty se
     * porovná s výpisem nadřazené složky ([children], `null` = nejde vypsat) a při neshodě
     * nahradí položkou shodnou bez ohledu na velikost písmen. Část bez protějšku zůstane,
     * jak je; cesta mimo [base] se jen normalizuje.
     */
    fun matchCase(path: String, base: String, children: (String) -> List<String>?): String {
        val root = normalizeAbsolute(base)
        val target = normalizeAbsolute(path)
        val rest =
            when {
                target == root -> return target
                root == "/" -> target.removePrefix("/")
                target.startsWith("$root/") -> target.substring(root.length + 1)
                else -> return target
            }
        var current = root
        for (segment in rest.split('/')) {
            val names = children(current)
            val actual =
                when {
                    names == null || segment in names -> segment
                    else -> names.firstOrNull { it.equals(segment, ignoreCase = true) } ?: segment
                }
            current = if (current == "/") "/$actual" else "$current/$actual"
        }
        return current
    }

    /**
     * Skutečná cesta složky [path] ve sdíleném úložišti [storageRoot] se skutečnou velikostí
     * písmen ([matchCase]). Odkaz `/sdcard` se nahradí kořenem úložiště. [canonical]
     * (`File.canonicalPath`) se použije, jen když [path] v úložišti neleží: na Androidu ho
     * počítá `realpath` přes `/proc/self/fd` a na úložišti FUSE může vrátit cestu jinde (pak by se
     * velikost písmen neopravila). Pojistka: cesta s malými písmeny může být i správná, když se
     * složka na disku tak opravdu jmenuje (`…/documents/projekty`).
     */
    fun realCasePath(path: String, storageRoot: String, canonical: String?, children: (String) -> List<String>?): String {
        val root = normalizeAbsolute(storageRoot)
        var normalized = normalizeAbsolute(path)
        for (alias in SDCARD_ALIASES) {
            if (normalized == alias || normalized.startsWith("$alias/")) {
                normalized = root + normalized.substring(alias.length)
                break
            }
        }
        val inside = root == "/" || normalized == root || normalized.startsWith("$root/", ignoreCase = true)
        val base =
            when {
                inside -> root + normalized.substring(minOf(root.length, normalized.length))
                canonical != null -> normalizeAbsolute(canonical)
                else -> normalized
            }
        return matchCase(base, root, children)
    }

    private val SDCARD_ALIASES = listOf("/sdcard", "/mnt/sdcard", "/storage/self/primary")

    /**
     * Cesta vaultu pro zobrazení (NAS-5): ve sdíleném úložišti [storageRoot] (i přes odkaz
     * `/sdcard`) bez jeho předpony, tedy `Documents/Poznámky` místo
     * `/storage/emulated/0/Documents/Poznámky`. Velikost písmen zůstane, jak je v [path]
     * (opravuje ji [realCasePath] při otevření); cesta jinde (karta, kořen úložiště) se jen
     * normalizuje. Slouží jen k zobrazení, k porovnání cest se nepoužívá.
     */
    fun storageDisplayPath(path: String, storageRoot: String): String {
        val root = normalizeAbsolute(storageRoot)
        val normalized = normalizeAbsolute(path)
        if (root == "/") return normalized
        val prefixes = listOf(root) + SDCARD_ALIASES
        for (prefix in prefixes) {
            if (normalized.startsWith("$prefix/", ignoreCase = true)) return normalized.substring(prefix.length + 1)
        }
        return normalized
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
