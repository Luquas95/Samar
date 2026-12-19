package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.DiffKind
import io.github.luquas95.samar.core.DiffLine

/** Řádek zobrazeného rozdílu: řádek textu nebo sbalený úsek beze změn. */
sealed interface DiffRow {
    /** Stabilní klíč do `LazyColumn`. */
    val key: String

    /** Řádek rozdílu na pozici [index] v původním seznamu. */
    data class Line(val index: Int, val line: DiffLine) : DiffRow {
        override val key: String get() = "l$index"
    }

    /** [count] nezměněných řádků od pozice [start]; klepnutí je rozbalí. */
    data class Folded(val start: Int, val count: Int) : DiffRow {
        override val key: String get() = "f$start"
    }
}

/**
 * Sbalení rozdílu: kolem změn zůstane [context] nezměněných řádků, delší úseky beze změn se
 * nahradí jedním [DiffRow.Folded]. Úseky začínající na pozicích z [expanded] zůstanou rozbalené.
 * Úsek o jediném řádku se nesbaluje (zabral by stejně místa). Bez změn se vrátí celý text.
 */
fun foldDiff(lines: List<DiffLine>, context: Int = 3, expanded: Set<Int> = emptySet()): List<DiffRow> {
    if (lines.none { it.isChange() }) return lines.mapIndexed { index, line -> DiffRow.Line(index, line) }
    val rows = ArrayList<DiffRow>()
    var index = 0
    while (index < lines.size) {
        if (lines[index].isChange()) {
            rows += DiffRow.Line(index, lines[index])
            index++
            continue
        }
        var end = index
        while (end < lines.size && !lines[end].isChange()) end++
        // Úsek beze změn [index, end): kontext za předchozí změnou a před další změnou.
        val keepStart = if (index == 0) 0 else context
        val keepEnd = if (end == lines.size) 0 else context
        val hiddenFrom = index + keepStart
        val hiddenTo = end - keepEnd
        if (hiddenTo - hiddenFrom > 1 && hiddenFrom !in expanded) {
            for (i in index until hiddenFrom) rows += DiffRow.Line(i, lines[i])
            rows += DiffRow.Folded(hiddenFrom, hiddenTo - hiddenFrom)
            for (i in hiddenTo until end) rows += DiffRow.Line(i, lines[i])
        } else {
            for (i in index until end) rows += DiffRow.Line(i, lines[i])
        }
        index = end
    }
    return rows
}

private fun DiffLine.isChange(): Boolean = kind == DiffKind.ADDED || kind == DiffKind.REMOVED
