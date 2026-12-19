package io.github.luquas95.samar.ui.maintenance

import io.github.luquas95.samar.core.DiffKind
import io.github.luquas95.samar.core.DiffLine
import org.junit.Assert.assertEquals
import org.junit.Test

class DiffFoldingTest {
    private fun same(count: Int, from: Int = 0) = List(count) { DiffLine(DiffKind.SAME, "r${from + it}") }

    /** Zápis řádků jako text: `=N` řádek beze změn, `+`/`-` změna, `…N` sbalený úsek. */
    private fun render(rows: List<DiffRow>): String =
        rows.joinToString(" ") { row ->
            when (row) {
                is DiffRow.Folded -> "…${row.count}@${row.start}"
                is DiffRow.Line ->
                    when (row.line.kind) {
                        DiffKind.ADDED -> "+${row.index}"
                        DiffKind.REMOVED -> "-${row.index}"
                        else -> "=${row.index}"
                    }
            }
        }

    @Test
    fun zmenaUprostredVelkehoSouboru() {
        val lines = same(139) + DiffLine(DiffKind.REMOVED, "staré") + DiffLine(DiffKind.ADDED, "nové") + same(9860, 141)
        val rows = foldDiff(lines)
        assertEquals("…136@0 =136 =137 =138 -139 +140 =141 =142 =143 …9857@144", render(rows))
        // Klíče jsou jedinečné (LazyColumn).
        assertEquals(rows.size, rows.map { it.key }.toSet().size)
    }

    @Test
    fun usekMeziZmenamiMaKontextZObouStran() {
        val lines = listOf(DiffLine(DiffKind.ADDED, "a")) + same(10, 1) + listOf(DiffLine(DiffKind.REMOVED, "b"))
        assertEquals("+0 =1 =2 =3 …4@4 =8 =9 =10 -11", render(foldDiff(lines)))
    }

    @Test
    fun kratkyUsekSeNesbali() {
        // 7 řádků mezi změnami = 3 + 1 + 3: jediný skrytý řádek se ukáže.
        val lines = listOf(DiffLine(DiffKind.ADDED, "a")) + same(7, 1) + listOf(DiffLine(DiffKind.ADDED, "b"))
        assertEquals("+0 =1 =2 =3 =4 =5 =6 =7 +8", render(foldDiff(lines)))
    }

    @Test
    fun rozbalenyUsekZustaneRozbaleny() {
        val lines = same(10) + DiffLine(DiffKind.ADDED, "a")
        assertEquals("…7@0 =7 =8 =9 +10", render(foldDiff(lines)))
        assertEquals("=0 =1 =2 =3 =4 =5 =6 =7 =8 =9 +10", render(foldDiff(lines, expanded = setOf(0))))
    }

    @Test
    fun bezZmenSeNicNesbali() {
        assertEquals("=0 =1", render(foldDiff(same(2))))
        assertEquals("", render(foldDiff(emptyList())))
    }
}
