package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.CoreJson
import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardOp
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.core.RecentNote
import io.github.luquas95.samar.core.WidgetKindInfo
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.ZoneOffset
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HomeModelTest {
    private fun widget(index: Int, kind: String, x: Int, y: Int, w: Int, h: Int, before: Int? = index) =
        DashboardWidget(index = index, kind = kind, x = x, y = y, w = w, h = h, minW = 2, minH = 2, before = before)

    /** Výchozí plocha Domů jako z jádra (`default_home`). */
    private val home =
        Dashboard(
            name = "home",
            file = "missing",
            rows = 9,
            order = listOf(0, 1, 2, 3, 4),
            widgets =
                listOf(
                    widget(0, "daily-note", 0, 0, 8, 4),
                    widget(1, "tasks", 8, 0, 4, 4),
                    widget(2, "recent", 0, 4, 5, 5),
                    widget(3, "calendar", 5, 4, 4, 5),
                    widget(4, "quick-note", 9, 4, 3, 5),
                ),
        )

    @Test
    fun operationsAreEncodedForTheCore() {
        assertEquals("""{"op":"add","kind":"search"}""", DashboardOp.Add("search").toJson())
        assertEquals("""{"op":"remove","index":2,"kind":"recent"}""", DashboardOp.Remove(2, "recent").toJson())
        assertEquals(
            """{"op":"place","index":1,"kind":"tasks","x":0,"y":3,"w":6,"h":2}""",
            DashboardOp.Place(1, "tasks", 0, 3, 6, 2).toJson(),
        )
        assertEquals(
            """{"op":"reorder","index":4,"kind":"quick-note","position":0}""",
            DashboardOp.Reorder(4, "quick-note", 0).toJson(),
        )
        assertEquals(
            """{"op":"set","index":0,"kind":"note","key":"heading","value":"Úvod \"A\""}""",
            DashboardOp.Set(0, "note", "heading", "Úvod \"A\"").toJson(),
        )
        assertEquals("""{"op":"reset"}""", DashboardOp.Reset.toJson())
    }

    @Test
    fun dashboardDecodesFromCoreJsonAndKeepsUnknownWidgets() {
        val json =
            """
            {"name":"home","title":"Domů","file":"corrupt","error":"chyba TOML","columns":12,"maxRows":24,
             "maxWidgets":200,"full":false,"rows":4,"order":[1,0],"todayQuery":"not done",
             "widgets":[
               {"index":0,"kind":"tasks","known":true,"title":"Úkoly dnes","module":"tasks","enabled":false,
                "x":0,"y":2,"w":4,"h":2,"minW":3,"minH":2,"options":{"filter":"today","count":5},
                "taskQuery":"not done","before":null,"budouci":1},
               {"index":1,"kind":"z-budoucnosti","known":false,"title":"Neznámý widget","enabled":true,
                "x":0,"y":0,"w":6,"h":2,"minW":1,"minH":1,"options":{}}
             ],
             "kinds":[{"id":"tasks","name":"Úkoly","module":"tasks","enabled":false,"w":4,"h":4,"minW":3,"minH":2}]}
            """.trimIndent()
        val board = CoreJson.decodeFromString(Dashboard.serializer(), json)
        assertTrue(board.corrupt)
        assertEquals("chyba TOML", board.error)
        val tasks = board.widgets[0]
        assertFalse(tasks.enabled)
        assertEquals("today", tasks.text("filter"))
        assertEquals(5L, tasks.int("count"))
        assertEquals("", tasks.text("count"))
        assertNull(tasks.int("filter"))
        assertNull(tasks.before)
        assertFalse(board.widgets[1].known)
        assertEquals(listOf(1, 0), board.order)
    }

    @Test
    fun phoneShowsOneColumnInReadingOrder() {
        val board = home.copy(order = listOf(2, 0, 1))
        assertFalse(HomeLayout.isGrid(599f))
        assertTrue(HomeLayout.isGrid(600f))
        // Dlaždice pod sebou mají nejvýš 5 a nejméně 2 řádky.
        assertEquals(5, HomeLayout.stackedRows(24))
        assertEquals(2, HomeLayout.stackedRows(1))
        assertEquals(4, HomeLayout.stackedRows(4))
        val gap = HomeLayout.GAP_DP
        val expected =
            listOf(2, 0, 1).sumOf { index ->
                val rows = HomeLayout.stackedRows(board.widgets[index].h)
                (rows * HomeLayout.ROW_DP + (rows - 1) * gap + gap).toDouble()
            }
        assertEquals(expected.toFloat(), HomeLayout.stackedHeight(board, editing = false), 0.01f)
        // Neplatné pořadí (soubor se změnil) se přeskočí, nespadne.
        assertEquals(0f, HomeLayout.stackedHeight(home.copy(order = listOf(99)), editing = false), 0.01f)
    }

    @Test
    fun gridGeometryMatchesTheDesktopColumns() {
        val cell = HomeLayout.cellWidth(width = 12 * 50f + 11 * 10f, columns = 12, gap = 10f)
        assertEquals(50f, cell, 0.01f)
        assertEquals(4 * 50f + 3 * 10f, HomeLayout.span(4, cell, 10f), 0.01f)
        assertEquals(0f, HomeLayout.span(0, cell, 10f), 0.01f)
        // Nulový počet sloupců ani úzká plocha nedají zápornou šířku.
        assertTrue(HomeLayout.cellWidth(10f, 0, 10f) > 0f)
        assertTrue(HomeLayout.cellWidth(5f, 12, 10f) > 0f)
        // V režimu úprav je pod plochou řádek navíc.
        assertTrue(HomeLayout.gridHeight(9, editing = true) > HomeLayout.gridHeight(9, editing = false))
        assertEquals(HomeLayout.ROW_DP, HomeLayout.gridHeight(0, editing = false), 0.01f)
        assertEquals(2, HomeLayout.cells(130f, 60f))
        assertEquals(-1, HomeLayout.cells(-40f, 60f))
        assertEquals(0, HomeLayout.cells(500f, 0f))
    }

    @Test
    fun draggingAndResizingStayOnTheGrid() {
        val tasks = home.widgets[1]
        assertEquals(Cells(5, 2, 4, 4), HomeEdits.dragged(tasks, Grab.MOVE, -3, 2))
        assertEquals(Cells(0, 0, 4, 4), HomeEdits.dragged(tasks, Grab.MOVE, -100, -100))
        assertEquals(Cells(8, 0, 6, 1), HomeEdits.dragged(tasks, Grab.RESIZE, 2, -3))
        assertEquals(Cells(8, 0, 1, 1), HomeEdits.dragged(tasks, Grab.RESIZE, -100, -100))
        assertEquals(Cells(8, 0, 5, 3), HomeEdits.resized(tasks, 1, -1))
        assertEquals(DashboardOp.Place(1, "tasks", 8, 0, 5, 3), HomeEdits.place(tasks, HomeEdits.resized(tasks, 1, -1)))
    }

    @Test
    fun upAndDownStopAtTheEdges() {
        assertNull(HomeEdits.step(home, 0, -1))
        assertEquals(1, HomeEdits.step(home, 0, 1))
        assertEquals(3, HomeEdits.step(home, 4, -1))
        assertNull(HomeEdits.step(home, 4, 1))
        assertNull(HomeEdits.step(home, 99, 1))
    }

    @Test
    fun stackedDropTargetFollowsTheFinger() {
        val heights = listOf(100f, 200f, 100f)
        assertEquals(0, HomeEdits.stackedTarget(heights, 0, 90f))
        assertEquals(1, HomeEdits.stackedTarget(heights, 0, 110f))
        assertEquals(2, HomeEdits.stackedTarget(heights, 0, 260f))
        assertEquals(2, HomeEdits.stackedTarget(heights, 0, 10_000f))
        assertEquals(0, HomeEdits.stackedTarget(heights, 2, -10_000f))
        assertEquals(1, HomeEdits.stackedTarget(heights, 2, -120f))
        assertEquals(2, HomeEdits.stackedTarget(heights, 2, 0f))
        assertEquals(5, HomeEdits.stackedTarget(heights, 5, 100f))
    }

    @Test
    fun catalogSearchIgnoresCaseAndDiacritics() {
        val kinds =
            listOf(
                WidgetKindInfo("tasks", "Úkoly", "Úkoly na dnešek"),
                WidgetKindInfo("recent", "Nedávné poznámky", "Naposledy upravené"),
                WidgetKindInfo("quick-note", "Rychlý zápis", "Připíše text"),
            )
        assertEquals(listOf("tasks"), HomeEdits.filterKinds(kinds, "ukol").map { it.id })
        assertEquals(listOf("quick-note"), HomeEdits.filterKinds(kinds, " RYCHLÝ ").map { it.id })
        assertEquals(listOf("recent"), HomeEdits.filterKinds(kinds, "naposledy").map { it.id })
        assertEquals(kinds, HomeEdits.filterKinds(kinds, "  "))
        assertTrue(HomeEdits.filterKinds(kinds, "graf").isEmpty())
    }

    @Test
    fun tileStateFollowsTheWidgetAfterAnEdit() {
        // Po přesunu je rychlý zápis první; jeho rozepsaný text jde s ním, nový widget nemá nic.
        val after =
            home.copy(
                widgets =
                    listOf(
                        widget(0, "quick-note", 0, 0, 3, 5, before = 4),
                        widget(1, "daily-note", 3, 0, 8, 4, before = 0),
                        widget(2, "search", 0, 5, 4, 3, before = null),
                    ),
            )
        assertEquals(mapOf(0 to "rozepsáno", 1 to "deník"), HomeEdits.carried(after, mapOf(4 to "rozepsáno", 0 to "deník", 3 to "pryč")))
        assertEquals(0, HomeEdits.moved(after, 4))
        assertNull(HomeEdits.moved(after, 3))
    }

    @Test
    fun editTimesAreLikeOnTheDesktop() {
        val zone = ZoneId.of("Europe/Prague")
        val today = LocalDate.of(2026, 12, 21)
        fun at(time: LocalDateTime) = time.atZone(zone).toInstant().toEpochMilli()
        assertEquals(EditedWhen.Today(14, 2), HomeDates.edited(at(LocalDateTime.of(2026, 12, 21, 14, 2)), today, zone))
        assertEquals(EditedWhen.Yesterday, HomeDates.edited(at(LocalDateTime.of(2026, 12, 20, 0, 0)), today, zone))
        assertEquals(EditedWhen.Date(18, 12), HomeDates.edited(at(LocalDateTime.of(2026, 12, 18, 9, 0)), today, zone))
        val notes =
            listOf(
                RecentNote("a.md", "a", mtimeMs = at(LocalDateTime.of(2026, 12, 20, 8, 0))),
                RecentNote("b.md", "b", mtimeMs = at(LocalDateTime.of(2026, 12, 20, 23, 59))),
                RecentNote("c.md", "c", mtimeMs = at(LocalDateTime.of(2026, 12, 21, 0, 1))),
                RecentNote("d.md", "d", mtimeMs = 0),
            )
        assertEquals(2, HomeDates.editedYesterday(notes, today, zone))
        assertEquals(EditedWhen.Date(1, 1), HomeDates.edited(0, today, ZoneOffset.UTC))
    }

    @Test
    fun recentLimitCoversWidgetsAndTheSummary() {
        assertEquals(HomeDates.RECENT_FOR_SUMMARY, HomeDates.recentLimit(home))
        val many =
            home.copy(
                widgets =
                    home.widgets +
                        DashboardWidget(5, "recent", options = buildJsonObject { put("count", 500) }),
            )
        assertEquals(200, HomeDates.recentLimit(many))
        val text = DashboardWidget(0, "recent", options = buildJsonObject { put("count", JsonPrimitive("5")) })
        assertNull(text.int("count"))
    }

    @Test
    fun `seznam v dlazdici pod sebou ukaze nejvys 6 radku a nabidne zobrazit vse`() {
        // Telefon: 188 úkolů → 6 řádků a „Zobrazit všech 188“.
        assertEquals(HomeLists.Cut(shown = 6, hidden = 182), HomeLists.cut(188, stacked = true, expanded = false))
        assertTrue(HomeLists.cut(188, stacked = true, expanded = false).more)
        // Přesně 6 a méně: bez řádku „Zobrazit všech“.
        assertFalse(HomeLists.cut(6, stacked = true, expanded = false).more)
        assertEquals(HomeLists.Cut(3, 0), HomeLists.cut(3, stacked = true, expanded = false))
        // Rozbalená dlaždice a mřížka (tablet, seznam se roluje uvnitř) ukážou vše.
        assertEquals(HomeLists.Cut(188, 0), HomeLists.cut(188, stacked = true, expanded = true))
        assertEquals(HomeLists.Cut(188, 0), HomeLists.cut(188, stacked = false, expanded = false))
        assertEquals(HomeLists.Cut(0, 0), HomeLists.cut(0, stacked = true, expanded = false))
    }

    @Test
    fun `pod sebou maji vysku podle obsahu jen seznamy a kalendar`() {
        val tasks = WidgetContent.Tasks(io.github.luquas95.samar.core.TaskQueryResult())
        assertTrue(HomeLists.wrapsInStack(tasks))
        assertTrue(HomeLists.wrapsInStack(WidgetContent.Recent(emptyList(), 8)))
        assertTrue(HomeLists.wrapsInStack(WidgetContent.Search("samar", emptyList())))
        assertTrue(HomeLists.wrapsInStack(WidgetContent.Calendar))
        assertTrue(HomeLists.wrapsInStack(WidgetContent.Block("a.md", 1, null, tasks = io.github.luquas95.samar.core.TaskQueryResult())))
        assertFalse(HomeLists.wrapsInStack(WidgetContent.Block("a.md", 1, null)))
        assertFalse(HomeLists.wrapsInStack(WidgetContent.Note("a.md", null)))
        assertFalse(HomeLists.wrapsInStack(WidgetContent.Quick("a.md")))
        assertFalse(HomeLists.wrapsInStack(WidgetContent.Loading))
    }

    @Test
    fun `zobrazit vse vede na Ukoly a hledani, jinde dlazdici rozbali`() {
        assertEquals(HomeLists.ShowAll.TASKS, HomeLists.showAll(WidgetContent.Tasks(io.github.luquas95.samar.core.TaskQueryResult())))
        assertEquals(HomeLists.ShowAll.SEARCH, HomeLists.showAll(WidgetContent.Search("samar", emptyList())))
        assertEquals(HomeLists.ShowAll.EXPAND, HomeLists.showAll(WidgetContent.Recent(emptyList(), 8)))
        assertEquals(HomeLists.ShowAll.EXPAND, HomeLists.showAll(WidgetContent.Block("a.md", 1, null, tasks = io.github.luquas95.samar.core.TaskQueryResult())))
    }
}
