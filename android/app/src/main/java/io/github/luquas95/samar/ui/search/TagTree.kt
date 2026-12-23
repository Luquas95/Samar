package io.github.luquas95.samar.ui.search

import io.github.luquas95.samar.core.TagCount

/**
 * Uzel stromu tagů. [name] je celé jméno (`projekt/samar`), [label] poslední část (`samar`).
 * [count] = počet poznámek z jádra; `null` u rodiče, který sám jako tag nikde není.
 */
data class TagNode(val name: String, val label: String, val count: Int?, val children: List<TagNode>)

/** Řádek zobrazeného stromu (nebo filtrovaného seznamu). */
data class TagRow(
    val name: String,
    val label: String,
    val depth: Int,
    val count: Int?,
    val hasChildren: Boolean,
    val expanded: Boolean,
)

/** Jméno tagu bez `#` a okrajových lomítek. */
fun normalizeTag(name: String): String = name.trim().removePrefix("#").trim('/')

private class TagBuilder(val name: String, val label: String) {
    var count: Int? = null
    val children = LinkedHashMap<String, TagBuilder>()

    fun build(): TagNode =
        TagNode(
            name = name,
            label = label,
            count = count,
            children = children.values.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.label }).map { it.build() },
        )
}

/** Strom z plochého seznamu tagů jádra (vnořené `a/b` jsou samostatné položky). */
fun buildTagTree(tags: List<TagCount>): List<TagNode> {
    val roots = LinkedHashMap<String, TagBuilder>()
    for (tag in tags) {
        val parts = normalizeTag(tag.name).split('/').filter { it.isNotEmpty() }
        if (parts.isEmpty()) continue
        var level: MutableMap<String, TagBuilder> = roots
        var node: TagBuilder? = null
        for (index in parts.indices) {
            val part = parts[index]
            val full = parts.subList(0, index + 1).joinToString("/")
            val next = level.getOrPut(part) { TagBuilder(full, part) }
            node = next
            level = next.children
        }
        val leaf = node ?: continue
        leaf.count = (leaf.count ?: 0) + tag.files
    }
    return roots.values.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.label }).map { it.build() }
}

/** Viditelné řádky stromu: děti jen u rozbalených uzlů z [expanded]. */
fun visibleRows(tree: List<TagNode>, expanded: Set<String>): List<TagRow> {
    val rows = mutableListOf<TagRow>()
    fun walk(nodes: List<TagNode>, depth: Int) {
        for (node in nodes) {
            val open = node.name in expanded
            rows += TagRow(node.name, node.label, depth, node.count, node.children.isNotEmpty(), open)
            if (open) walk(node.children, depth + 1)
        }
    }
    walk(tree, 0)
    return rows
}

/** Ploché řádky tagů, jejichž jméno obsahuje [filter] (bez ohledu na velikost a diakritiku). */
fun filterRows(tags: List<TagCount>, filter: String): List<TagRow> {
    val needle = foldForMatch(normalizeTag(filter))
    return tags
        .map { it.copy(name = normalizeTag(it.name)) }
        .filter { it.name.isNotEmpty() && foldForMatch(it.name).contains(needle) }
        .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.name })
        .map { TagRow(it.name, it.name, 0, it.files, hasChildren = false, expanded = false) }
}

/** Nadřazené tagy (`a/b/c` → `a`, `a/b`), aby šel strom rozbalit až k tagu. */
fun ancestorsOf(tag: String): List<String> {
    val parts = normalizeTag(tag).split('/').filter { it.isNotEmpty() }
    return (1 until parts.size).map { parts.subList(0, it).joinToString("/") }
}

/**
 * Tag z dotazu hledání, který začíná `#` (`#projekt/samar` → `projekt/samar`), pro řádek
 * „Zobrazit tag“ nad výsledky. Bez `#`, s mezerou uvnitř nebo jen `#` vrátí `null`.
 */
fun tagOfQuery(query: String): String? {
    val trimmed = query.trim()
    if (!trimmed.startsWith('#')) return null
    return normalizeTag(trimmed).takeIf { tag -> tag.isNotEmpty() && tag.none { it.isWhitespace() } }
}

/**
 * Jméno tagu [tag] tak, jak je ve vaultu (bez ohledu na velikost písmen), včetně rodiče, který
 * sám jako tag není (`osobní` u `osobní/zdraví`); `null`, když takový tag není.
 */
fun findTag(tags: List<TagCount>, tag: String): String? {
    val wanted = normalizeTag(tag)
    if (wanted.isEmpty()) return null
    val candidates =
        tags
            .asSequence()
            .map { normalizeTag(it.name) }
            .flatMap { sequenceOf(it) + ancestorsOf(it) }
            .filter { it.equals(wanted, ignoreCase = true) }
            .toList()
    // Přesná shoda má přednost před tagem, který se liší jen velikostí písmen.
    return candidates.firstOrNull { it == wanted } ?: candidates.firstOrNull()
}
