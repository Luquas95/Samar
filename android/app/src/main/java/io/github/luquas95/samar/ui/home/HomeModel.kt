package io.github.luquas95.samar.ui.home

import io.github.luquas95.samar.core.Dashboard
import io.github.luquas95.samar.core.DashboardOp
import io.github.luquas95.samar.core.DashboardWidget
import io.github.luquas95.samar.core.RecentNote
import io.github.luquas95.samar.core.WidgetKindInfo
import java.text.Normalizer
import java.time.Instant
import java.time.LocalDate
import java.time.LocalDateTime
import java.time.ZoneId
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Druhy widgetů (hodnoty `kind` v souboru plochy, stejné jako na počítači). */
object WidgetKinds {
    const val DAILY_NOTE = "daily-note"
    const val TASKS = "tasks"
    const val CALENDAR = "calendar"
    const val RECENT = "recent"
    const val GRAPH = "graph"
    const val NOTE = "note"
    const val BLOCK = "block"
    const val SEARCH = "search"
    const val QUICK_NOTE = "quick-note"

    /** Druhy, pro které Android zatím nemá data ani vykreslení (graf odkazů). */
    val NOT_ON_ANDROID: Set<String> = setOf(GRAPH)

    /** Druhy s nastavením (ozubené kolo), stejně jako na počítači. */
    val WITH_SETTINGS: Set<String> = setOf(TASKS, RECENT, GRAPH, NOTE, BLOCK, SEARCH, QUICK_NOTE)

    /** Widget potřebuje vybrat poznámku: po přidání se rovnou otevře nastavení (jako na počítači). */
    val NEEDS_NOTE: Set<String> = setOf(NOTE, BLOCK)
}

/**
 * Geometrie plochy na Androidu. Mřížka má [Dashboard.columns] sloupců jako na počítači; od
 * [GRID_MIN_WIDTH_DP] šířky obsahu (tablet, telefon na šířku) jsou dlaždice v mřížce se stejnými
 * sloupci a rozpětím, užší plocha (telefon) je skládá pod sebe v pořadí čtení.
 */
object HomeLayout {
    /** Užší plocha skládá widgety pod sebe (ADR 0058: na počítači 720 px). */
    const val GRID_MIN_WIDTH_DP = 600f

    /** Výška řádku mřížky (počítač 72 px). */
    const val ROW_DP = 72f

    /** Mezera mezi buňkami; v režimu úprav menší (jako na počítači). */
    const val GAP_DP = 12f
    const val EDIT_GAP_DP = 10f

    /** Pod sebou má dlaždice nejvýš tolik řádků (jako na počítači). */
    const val STACK_MAX_ROWS = 5

    /** Pod sebou nejméně řádků, ať se vejde hlavička a obsah. */
    const val STACK_MIN_ROWS = 2

    fun isGrid(widthDp: Float): Boolean = widthDp >= GRID_MIN_WIDTH_DP

    fun gap(editing: Boolean): Float = if (editing) EDIT_GAP_DP else GAP_DP

    /** Šířka sloupce mřížky. */
    fun cellWidth(width: Float, columns: Int, gap: Float): Float {
        val count = max(columns, 1)
        return max((width - gap * (count - 1)) / count, 1f)
    }

    /** Rozměr [cells] buněk velikosti [unit] s mezerami mezi nimi. */
    fun span(cells: Int, unit: Float, gap: Float): Float = cells * unit + max(cells - 1, 0) * gap

    /** Řádky dlaždice pod sebou. */
    fun stackedRows(h: Int): Int = h.coerceIn(STACK_MIN_ROWS, STACK_MAX_ROWS)

    /** Výška mřížky v dp; v režimu úprav o řádek víc (místo pro tažení dolů). */
    fun gridHeight(rows: Int, editing: Boolean): Float {
        val count = max(rows + if (editing) 1 else 0, 1)
        return span(count, ROW_DP, gap(editing))
    }

    /** Výška dlaždic pod sebou v dp (s mezerami). */
    fun stackedHeight(board: Dashboard, editing: Boolean): Float {
        val gap = gap(editing)
        return board.order.sumOf { index ->
            val widget = board.widgets.getOrNull(index) ?: return@sumOf 0.0
            (span(stackedRows(widget.h), ROW_DP, gap) + gap).toDouble()
        }.toFloat()
    }

    /** Posun prstu v buňkách (zaokrouhleně). */
    fun cells(delta: Float, cell: Float): Int = if (cell <= 0f) 0 else (delta / cell).roundToInt()
}

/**
 * Seznamy v dlaždicích. Na telefonu (dlaždice pod sebou) by seznam s vlastním rolováním zachytil
 * posun prstem a stránka by se přes dlaždici nedala posunout dál. Pod sebou se proto seznamy
 * uvnitř nerolují: dlaždice má výšku podle obsahu, ukáže nejvýš [STACK_ROWS] řádků a pod nimi
 * řádek „Zobrazit všech N“ ([showAll]). V mřížce (tablet) se seznam roluje uvnitř dlaždice a po
 * dojetí na konec předá posun stránce (vnořené rolování Compose).
 */
object HomeLists {
    /** Kolik řádků seznamu ukáže dlaždice pod sebou, než nabídne „Zobrazit všech“. */
    const val STACK_ROWS = 6

    /** Ukázaných řádků [shown] a skrytých [hidden] (ty nabídne řádek „Zobrazit všech“). */
    data class Cut(val shown: Int, val hidden: Int) {
        val more: Boolean get() = hidden > 0
    }

    /**
     * Kolik z [total] řádků ukázat: v mřížce ([stacked] = false) a v rozbalené dlaždici
     * ([expanded]) všechny, pod sebou nejvýš [STACK_ROWS].
     */
    fun cut(total: Int, stacked: Boolean, expanded: Boolean): Cut {
        val count = max(total, 0)
        val shown = if (!stacked || expanded) count else min(count, STACK_ROWS)
        return Cut(shown, count - shown)
    }

    /**
     * Má mít dlaždice pod sebou výšku podle obsahu? Seznamy a kalendář ano (nerolují se, nesmí se
     * oříznout); ostatní (výňatek poznámky, kód, rychlý zápis) mají pevnou výšku podle řádků
     * mřížky a co se nevejde, se ořízne (klepnutí otevře poznámku).
     */
    fun wrapsInStack(content: WidgetContent): Boolean =
        when (content) {
            is WidgetContent.Recent, is WidgetContent.Tasks, is WidgetContent.Search, WidgetContent.Calendar -> true
            is WidgetContent.Block -> content.tasks != null
            else -> false
        }

    /** Kam vede „Zobrazit všech“: obrazovka Úkoly, hledání s dotazem widgetu, nebo rozbalit dlaždici. */
    enum class ShowAll { TASKS, SEARCH, EXPAND }

    fun showAll(content: WidgetContent): ShowAll =
        when (content) {
            is WidgetContent.Tasks -> ShowAll.TASKS
            is WidgetContent.Search -> ShowAll.SEARCH
            else -> ShowAll.EXPAND
        }
}

/** Co se na dlaždici táhne: celá dlaždice, nebo roh pro změnu velikosti (vpravo dole). */
enum class Grab { MOVE, RESIZE }

/** Obdélník v buňkách mřížky. */
data class Cells(val x: Int, val y: Int, val w: Int, val h: Int)

/** Pravidla úprav dotykem, která nejsou v jádru (převod gest na úpravy). */
object HomeEdits {
    /**
     * Obdélník tažené dlaždice podle posunu o [dx], [dy] buněk: přesun hýbe rohem, změna
     * velikosti pravým dolním rohem. Meze mřížky a nejmenší velikost hlídá jádro.
     */
    fun dragged(widget: DashboardWidget, grab: Grab, dx: Int, dy: Int): Cells =
        when (grab) {
            Grab.MOVE -> Cells(max(widget.x + dx, 0), max(widget.y + dy, 0), widget.w, widget.h)
            Grab.RESIZE -> Cells(widget.x, widget.y, max(widget.w + dx, 1), max(widget.h + dy, 1))
        }

    /** Změna velikosti tlačítky (širší, užší, vyšší, nižší) o [dw], [dh] buněk. */
    fun resized(widget: DashboardWidget, dw: Int, dh: Int): Cells =
        Cells(widget.x, widget.y, max(widget.w + dw, 1), max(widget.h + dh, 1))

    fun place(widget: DashboardWidget, cells: Cells): DashboardOp.Place =
        DashboardOp.Place(widget.index, widget.kind, cells.x, cells.y, cells.w, cells.h)

    /** Pozice widgetu [index] v pořadí čtení, nebo -1. */
    fun position(board: Dashboard, index: Int): Int = board.order.indexOf(index)

    /** Cílová pozice pro „Posunout výš/níž“; `null` na kraji. */
    fun step(board: Dashboard, index: Int, delta: Int): Int? {
        val at = position(board, index)
        if (at < 0) return null
        val target = at + delta
        return target.takeIf { it in board.order.indices && it != at }
    }

    /**
     * Pozice, kam padne dlaždice tažená pod sebou: [heights] = výšky dlaždic v pořadí čtení
     * (s mezerou), [from] = pozice tažené, [offset] = posun prstu (kladný dolů). Dlaždice
     * přeskočí souseda, když střed tažené přejde přes jeho střed.
     */
    fun stackedTarget(heights: List<Float>, from: Int, offset: Float): Int {
        if (from !in heights.indices) return from
        var target = from
        if (offset > 0) {
            var travelled = offset
            var i = from + 1
            while (i < heights.size && travelled > heights[i] / 2) {
                travelled -= heights[i]
                target = i
                i++
            }
        } else if (offset < 0) {
            var travelled = -offset
            var i = from - 1
            while (i >= 0 && travelled > heights[i] / 2) {
                travelled -= heights[i]
                target = i
                i--
            }
        }
        return target
    }

    /**
     * Stav dlaždic ([state] podle pořadí před úpravou) přenesený na plochu [board] po úpravě
     * podle [DashboardWidget.before]. Nové widgety a odebrané stav nemají.
     */
    fun <T> carried(board: Dashboard, state: Map<Int, T>): Map<Int, T> =
        buildMap {
            for (widget in board.widgets) {
                val value = widget.before?.let(state::get) ?: continue
                put(widget.index, value)
            }
        }

    /** Nové pořadí widgetu, který měl před úpravou pořadí [before]; `null` = už není. */
    fun moved(board: Dashboard, before: Int): Int? = board.widgets.firstOrNull { it.before == before }?.index

    /** Druhy pro nabídku „Přidat widget“ podle hledání (název i popis, bez ohledu na diakritiku). */
    fun filterKinds(kinds: List<WidgetKindInfo>, query: String): List<WidgetKindInfo> {
        val needle = fold(query.trim())
        if (needle.isEmpty()) return kinds
        return kinds.filter { fold(it.name).contains(needle) || fold(it.description).contains(needle) || it.id.contains(needle) }
    }

    /** Malá písmena bez diakritiky (hledání „ukol“ najde „Úkoly“). */
    fun fold(text: String): String =
        Normalizer.normalize(text.lowercase(), Normalizer.Form.NFD).replace(Regex("\\p{M}+"), "")
}

/** Čas úpravy poznámky jako na počítači: „dnes 14:02“, „včera“, „18. 12.“. */
sealed interface EditedWhen {
    data class Today(val hour: Int, val minute: Int) : EditedWhen

    data object Yesterday : EditedWhen

    data class Date(val day: Int, val month: Int) : EditedWhen
}

object HomeDates {
    fun edited(mtimeMs: Long, today: LocalDate, zone: ZoneId = ZoneId.systemDefault()): EditedWhen {
        val time = LocalDateTime.ofInstant(Instant.ofEpochMilli(mtimeMs), zone)
        val date = time.toLocalDate()
        return when (date) {
            today -> EditedWhen.Today(time.hour, time.minute)
            today.minusDays(1) -> EditedWhen.Yesterday
            else -> EditedWhen.Date(date.dayOfMonth, date.monthValue)
        }
    }

    /** Počet poznámek upravených včera (souhrn v hlavičce, jako na počítači). */
    fun editedYesterday(notes: List<RecentNote>, today: LocalDate, zone: ZoneId = ZoneId.systemDefault()): Int =
        notes.count { edited(it.mtimeMs, today, zone) == EditedWhen.Yesterday }

    /** Kolik nedávných poznámek načíst: nejvíc podle widgetů (volba `count`), aspoň pro souhrn. */
    fun recentLimit(board: Dashboard): Int {
        val counts = board.widgets.filter { it.kind == WidgetKinds.RECENT }.map { (it.int("count") ?: 8L).toInt() }
        return min(max(counts.maxOrNull() ?: 0, RECENT_FOR_SUMMARY), 200)
    }

    /** Nedávné poznámky pro souhrn „upravené včera“ (počítač čte 40). */
    const val RECENT_FOR_SUMMARY = 40
}
